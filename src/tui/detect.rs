use crate::theme::{Background, ColorDepth, ColorProbePlan, plan_color_depth};
use std::{
    env,
    io::{self, IsTerminal},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[cfg(unix)]
const TRUECOLOR_PROBE: &[u8] = b"\x1b[48;2;1;2;3m\x1bP$qm\x1b\\\x1b[0m\x1b[c";
#[cfg(unix)]
const PROBE_TIMEOUT: Duration = Duration::from_millis(200);
#[cfg(unix)]
const DA1_DRAIN_GRACE: Duration = Duration::from_millis(30);
#[cfg(unix)]
const MAX_PROBE_BYTES: usize = 512;

pub fn detect(enabled: bool) -> Background {
    if !enabled {
        return Background::Disabled;
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Background::Unavailable("not a terminal".into());
    }
    let mut options = terminal_colorsaurus::QueryOptions::default();
    options.timeout = Duration::from_millis(900);
    let result = terminal_colorsaurus::background_color(options);
    #[cfg(unix)]
    unsafe {
        libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH);
    }
    match result {
        Ok(color) => Background::Detected(color.scale_to_8bit()),
        Err(error) => Background::Unavailable(error.to_string()),
    }
}

/// Detect the terminal's safe color capability from environment variables and (on Unix SSH/ambiguous
/// `TERM` sessions) a fast non-destructive `DECRQSS` + `DA1` probe.
pub fn detect_color_depth(cancel: &AtomicBool) -> ColorDepth {
    let plan = plan_color_depth(
        env::var("NO_COLOR").ok().as_deref(),
        env::var("CQS_COLOR").ok().as_deref(),
        env::var("COLORTERM").ok().as_deref(),
        env::var("TERM").ok().as_deref(),
        env::var("TERM_PROGRAM").ok().as_deref(),
        env::var("WT_SESSION").ok().as_deref(),
    );
    match plan {
        ColorProbePlan::Definite(depth) => depth,
        ColorProbePlan::ProbeTrueColor { fallback } => {
            if cancel.load(Ordering::SeqCst)
                || !io::stdin().is_terminal()
                || !io::stdout().is_terminal()
            {
                return fallback;
            }
            #[cfg(unix)]
            {
                if probe_truecolor_unix(cancel) == Some(true) {
                    ColorDepth::TrueColor
                } else {
                    fallback
                }
            }
            #[cfg(not(unix))]
            {
                let _ = fallback;
                // Modern Windows ConPTY / Windows Terminal supports 24-bit True Color natively.
                ColorDepth::TrueColor
            }
        }
    }
}

/// Parse a `DECRQSS` SGR status reply (`ESC P <status> $ r <sgr> m ESC \`) for our `48;2;1;2;3`
/// truecolor probe. Returns `Some(true)` if 24-bit RGB was preserved, `Some(false)` if rejected
/// or downgraded, or `None` if no complete `DECRQSS` reply is present yet.
#[cfg(any(unix, test))]
pub(crate) fn parse_decrqss_truecolor(buf: &[u8]) -> Option<bool> {
    let mut i = 0;
    while i + 2 < buf.len() {
        if buf[i] == 0x1b && buf[i + 1] == b'P' {
            let body_start = i + 2;
            let mut end = None;
            let mut j = body_start;
            while j < buf.len() {
                if buf[j] == 0x07 || buf[j] == 0x9c {
                    end = Some((j, j + 1));
                    break;
                }
                if buf[j] == 0x1b && j + 1 < buf.len() && buf[j + 1] == b'\\' {
                    end = Some((j, j + 2));
                    break;
                }
                j += 1;
            }
            let (body_end, next_i) = end?;
            let body = &buf[body_start..body_end];
            if body.starts_with(b"0$r") {
                return Some(false);
            }
            if let Some(rest) = body.strip_prefix(b"1$r") {
                let s = String::from_utf8_lossy(rest);
                if s.ends_with('m') {
                    let supported = s.contains("48;2;1;2;3")
                        || s.contains("48:2::1:2:3")
                        || s.contains("48:2:0:1:2:3")
                        || s.contains("48:2:1:2:3");
                    return Some(supported);
                }
            }
            i = next_i;
        } else {
            i += 1;
        }
    }
    None
}

/// Detect a complete Primary Device Attributes (`DA1`) sentinel reply (`ESC [ ? <digits;> c`).
#[cfg(any(unix, test))]
pub(crate) fn has_da1_response(buf: &[u8]) -> bool {
    let mut i = 0;
    while i + 3 < buf.len() {
        if buf[i] == 0x1b && buf[i + 1] == b'[' && buf[i + 2] == b'?' {
            let mut j = i + 3;
            let mut has_digit = false;
            while j < buf.len() && (buf[j].is_ascii_digit() || buf[j] == b';') {
                if buf[j].is_ascii_digit() {
                    has_digit = true;
                }
                j += 1;
            }
            if has_digit && j < buf.len() && buf[j] == b'c' {
                return true;
            }
        }
        i += 1;
    }
    false
}

#[cfg(unix)]
fn probe_truecolor_unix(cancel: &AtomicBool) -> Option<bool> {
    use std::{io::Write, time::Instant};

    struct RawGuard;
    impl Drop for RawGuard {
        fn drop(&mut self) {
            loop {
                match crossterm::terminal::disable_raw_mode() {
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    _ => break,
                }
            }
            unsafe {
                libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH);
            }
        }
    }

    if cancel.load(Ordering::SeqCst) || super::tty_disconnected() {
        return None;
    }
    crossterm::terminal::enable_raw_mode().ok()?;
    let _raw_guard = RawGuard;

    unsafe {
        libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH);
    }
    {
        let mut stdout = io::stdout();
        if stdout.write_all(TRUECOLOR_PROBE).is_err() || stdout.flush().is_err() {
            return None;
        }
    }

    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut buf = Vec::with_capacity(64);
    let mut chunk = [0u8; 128];
    let mut result: Option<bool> = None;
    let mut drain_until: Option<Instant> = None;

    while buf.len() < MAX_PROBE_BYTES {
        if cancel.load(Ordering::SeqCst) {
            return None;
        }
        let now = Instant::now();
        let stop_at = drain_until.map_or(deadline, |d| d.min(deadline));
        if now >= stop_at {
            break;
        }
        let wait_ms = stop_at.saturating_duration_since(now).as_millis().min(25) as libc::c_int;
        let mut pfd = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, wait_ms) };
        if rc < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if rc == 0 {
            continue;
        }
        if pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
            break;
        }
        if pfd.revents & libc::POLLIN != 0 {
            let mut avail: libc::c_int = 0;
            let ioctl_rc =
                unsafe { libc::ioctl(libc::STDIN_FILENO, libc::FIONREAD as _, &mut avail) };
            if ioctl_rc == 0 && avail == 0 {
                break;
            }
            let max_read = chunk.len().min(MAX_PROBE_BYTES - buf.len());
            let n = unsafe { libc::read(libc::STDIN_FILENO, chunk.as_mut_ptr().cast(), max_read) };
            if n <= 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n as usize]);
            if result.is_none()
                && let Some(parsed) = parse_decrqss_truecolor(&buf)
            {
                result = Some(parsed);
                if has_da1_response(&buf) {
                    break;
                }
                drain_until = Some(Instant::now() + DA1_DRAIN_GRACE);
            } else if has_da1_response(&buf) {
                break;
            }
        }
    }

    result.or_else(|| parse_decrqss_truecolor(&buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_and_nonterminal_detection_do_not_query() {
        assert_eq!(detect(false), Background::Disabled);
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            assert!(
                matches!(detect(true), Background::Unavailable(reason) if reason == "not a terminal")
            );
        }
    }

    #[test]
    fn decrqss_and_da1_parsers_distinguish_truecolor_and_non_truecolor_terminals() {
        // Semicolon truecolor reply (Windows Terminal, Kitty, VTE, tmux Tc)
        let wt = b"\x1bP1$r0;48;2;1;2;3m\x1b\\\x1b[?1;2c";
        assert_eq!(parse_decrqss_truecolor(wt), Some(true));
        assert!(has_da1_response(wt));

        // ISO-8613-6 colon truecolor replies (XTerm, Ghostty, WezTerm, Foot)
        assert_eq!(
            parse_decrqss_truecolor(b"\x1bP1$r0;48:2::1:2:3m\x1b\\"),
            Some(true)
        );
        assert_eq!(
            parse_decrqss_truecolor(b"\x1bP1$r48:2:0:1:2:3m\x1b\\"),
            Some(true)
        );
        assert_eq!(
            parse_decrqss_truecolor(b"\x1bP1$r48:2:1:2:3m\x1b\\"),
            Some(true)
        );

        // Terminal that downgraded or misparsed `48;2;1;2;3` into bold/dim/italic or 256-color
        assert_eq!(
            parse_decrqss_truecolor(b"\x1bP1$r0;1;2;3m\x1b\\\x1b[?1;2c"),
            Some(false)
        );
        assert_eq!(
            parse_decrqss_truecolor(b"\x1bP1$r0;48;5;16m\x1b\\\x1b[?1;2c"),
            Some(false)
        );
        assert_eq!(parse_decrqss_truecolor(b"\x1bP0$r\x1b\\"), Some(false));

        // Xshell 8 default: ignores DECRQSS and replies only to DA1
        let xshell = b"\x1b[?1;2c";
        assert_eq!(parse_decrqss_truecolor(xshell), None);
        assert!(has_da1_response(xshell));
        assert!(!has_da1_response(b"\x1b[?1;2"));
    }

    #[test]
    fn env_plan_handles_xshell_ssh_truecolor_linux_console_and_overrides() {
        assert_eq!(
            plan_color_depth(
                Some("1"),
                None,
                Some("truecolor"),
                Some("xterm-256color"),
                None,
                None
            ),
            ColorProbePlan::Definite(ColorDepth::None)
        );
        assert_eq!(
            plan_color_depth(None, Some("truecolor"), None, Some("xterm"), None, None),
            ColorProbePlan::Definite(ColorDepth::TrueColor)
        );
        assert_eq!(
            plan_color_depth(
                None,
                Some("256"),
                Some("truecolor"),
                Some("xterm-256color"),
                None,
                None
            ),
            ColorProbePlan::Definite(ColorDepth::Ansi256)
        );
        assert_eq!(
            plan_color_depth(None, None, None, Some("dumb"), None, None),
            ColorProbePlan::Definite(ColorDepth::None)
        );
        assert_eq!(
            plan_color_depth(
                None,
                None,
                Some("truecolor"),
                Some("xterm-256color"),
                None,
                None
            ),
            ColorProbePlan::Definite(ColorDepth::TrueColor)
        );
        assert_eq!(
            plan_color_depth(None, None, None, Some("xterm-ghostty"), None, None),
            ColorProbePlan::Definite(ColorDepth::TrueColor)
        );
        assert_eq!(
            plan_color_depth(
                None,
                None,
                None,
                Some("xterm-256color"),
                Some("Apple_Terminal"),
                None
            ),
            ColorProbePlan::Definite(ColorDepth::Ansi256)
        );
        assert_eq!(
            plan_color_depth(None, None, None, Some("linux"), None, None),
            ColorProbePlan::Definite(ColorDepth::Ansi16)
        );
        // Xshell 8 default (`TERM=xterm`, no `COLORTERM`) and SSH `TERM=xterm-256color` probe live terminal
        assert_eq!(
            plan_color_depth(None, None, None, Some("xterm"), None, None),
            ColorProbePlan::ProbeTrueColor {
                fallback: ColorDepth::Ansi256
            }
        );
        assert_eq!(
            plan_color_depth(None, None, None, Some("xterm-256color"), None, None),
            ColorProbePlan::ProbeTrueColor {
                fallback: ColorDepth::Ansi256
            }
        );
    }
}
