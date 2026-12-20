use std::{
    fs,
    process::{Command, Stdio},
};

fn cli(home: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cqs"));
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env_remove("CQS_LANG")
        .env_remove("CQS_GH_PROXY")
        .env_remove("GH_PROXY")
        .stdin(Stdio::null());
    command
}
#[test]
fn metadata_commands_have_no_startup_side_effects() {
    let temp = tempfile::tempdir().unwrap();
    for args in [
        &["--help"][..],
        &["--version"],
        &["--lang", "zh-CN", "languages"],
        &["list", "--json"],
        &["proxy-env", "off"],
        &["proxy-env", "off", "--shell", "fish"],
    ] {
        let output = cli(temp.path()).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}

#[test]
fn proxy_environment_command_is_shell_specific_and_has_no_filesystem_side_effects() {
    let temp = tempfile::tempdir().unwrap();
    let output = cli(temp.path())
        .args(["proxy-env", "off", "--shell", "fish"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "set -e http_proxy\nset -e https_proxy\nset -e all_proxy\nset -e no_proxy\nset -e HTTP_PROXY\nset -e HTTPS_PROXY\nset -e ALL_PROXY\nset -e NO_PROXY\ntrue\n"
    );
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}
#[test]
fn noninteractive_start_and_unknown_actions_fail_without_writes() {
    let temp = tempfile::tempdir().unwrap();
    for args in [
        &[][..],
        &["run", "unknown"],
        &["--wat"],
        &["run", "bbr.enable", "--set", "qdisc=invalid"],
        &["run", "test.ip", "--set", "ip_family=ipv4;id"],
        &["run", "test.ip", "--set", "full_ip=yes"],
        &["run", "test.ai", "--set", "report_mode=json"],
        &["run", "test.ai", "--set", "target_ip=-j"],
        &["run", "test.ai", "--set", "target_ip=127.0.0.1"],
        &["batch", "ssh.key"],
    ] {
        let output = cli(temp.path()).args(args).output().unwrap();
        assert!(!output.status.success());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}
#[test]
fn common_tools_and_ai_have_individual_bilingual_entries() {
    for locale in ["zh-CN", "en-US"] {
        let temp = tempfile::tempdir().unwrap();
        let output = cli(temp.path())
            .args(["--lang", locale, "list", "--json"])
            .output()
            .unwrap();
        assert!(output.status.success());
        let rows: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let rows = rows.as_array().unwrap();
        for package in [
            "curl", "wget", "nano", "unzip", "tar", "tmux", "iftop", "btop", "gdu", "fzf", "git",
            "gh",
        ] {
            let id = format!("tools.{package}");
            let row = rows.iter().find(|r| r["id"] == id).expect(&id);
            assert_eq!(row["group"], "tools");
            assert_eq!(row["parameters"], serde_json::json!([]));
            assert_eq!(row["root"], true);
            assert!(row["label"].as_str().unwrap().contains(package));
        }
        let all = rows.iter().find(|r| r["id"] == "tools.install").unwrap();
        assert_eq!(all["parameters"][0]["default"], "all");
        assert_eq!(
            all["parameters"][0]["choices"],
            serde_json::json!([
                "all", "curl", "wget", "nano", "unzip", "tar", "tmux", "iftop", "btop", "gdu",
                "fzf", "git", "gh"
            ])
        );
        for id in ["ai.pi.install", "ai.claude.install", "ai.codex.install"] {
            let row = rows.iter().find(|r| r["id"] == id).expect(id);
            assert_eq!(row["group"], "ai");
            assert_eq!(row["root"], false);
            assert_eq!(row["interactive"], false);
            assert_eq!(row["mutates"], true);
        }
        let status = rows.iter().find(|r| r["id"] == "ai.status").unwrap();
        assert_eq!(status["mutates"], false);
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}

#[test]
fn command_line_language_overrides_environment_and_toml_preference() {
    let temp = tempfile::tempdir().unwrap();
    let config = temp.path().join("preferences.toml");
    fs::write(&config, "language = 'zh-CN'\n").unwrap();
    let output = cli(temp.path())
        .args(["--config", config.to_str().unwrap(), "--help"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("服务器工具箱"));
    let output = cli(temp.path())
        .env("CQS_LANG", "en-US")
        .args(["--config", config.to_str().unwrap(), "--help"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("server toolbox"));
    let output = cli(temp.path())
        .env("CQS_LANG", "en-US")
        .args([
            "--config",
            config.to_str().unwrap(),
            "--lang",
            "zh-CN",
            "--help",
        ])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("服务器工具箱"));
}
#[test]
fn list_json_exposes_stable_ids_and_parameter_schema() {
    let temp = tempfile::tempdir().unwrap();
    let output = cli(temp.path())
        .args(["--lang", "zh-CN", "list", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let rows: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let ssh = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "ssh.key")
        .unwrap();
    assert_eq!(ssh["parameters"][0]["name"], "public_key");
    assert_eq!(ssh["parameters"][0]["required"], true);
    let quality = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "test.ip")
        .unwrap();
    assert!(
        quality["label"]
            .as_str()
            .unwrap()
            .contains("xykt/IPQuality")
    );
    assert_eq!(quality["interactive"], true);
    assert_eq!(quality["parameters"][0]["name"], "ip_family");
    assert_eq!(quality["parameters"][0]["default"], "dual");
    assert_eq!(quality["parameters"][1]["name"], "full_ip");
    assert_eq!(quality["parameters"][1]["default"], "off");
    let ai_check = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "test.ai")
        .unwrap();
    assert!(ai_check["label"].as_str().unwrap().contains("ipforai.cc"));
    assert_eq!(ai_check["group"], "tests");
    assert_eq!(ai_check["root"], false);
    assert_eq!(ai_check["mutates"], false);
    assert_eq!(ai_check["interactive"], true);
    assert_eq!(ai_check["parameters"][0]["name"], "report_mode");
    assert_eq!(ai_check["parameters"][0]["default"], "standard");
    assert_eq!(ai_check["parameters"][1]["name"], "share_link");
    assert_eq!(ai_check["parameters"][1]["default"], "off");
    assert_eq!(ai_check["parameters"][2]["name"], "target_ip");
    assert_eq!(ai_check["parameters"][2]["required"], false);
    let kernel = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "kernel.install")
        .unwrap();
    assert_eq!(kernel["available"], true);
    assert!(kernel["unavailable_reason"].is_null());
    for id in ["kernel.list", "kernel.remove", "bbr.enable"] {
        let action = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .unwrap();
        assert_eq!(action["available"], true);
    }
}

#[test]
fn kernel_install_exposes_standard_max_and_optional_version_in_both_languages() {
    for locale in ["zh-CN", "en-US"] {
        let temp = tempfile::tempdir().unwrap();
        let output = cli(temp.path())
            .args(["--lang", locale, "--yes", "list", "--json"])
            .output()
            .unwrap();
        assert!(output.status.success());
        let actions: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let kernel = actions
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "kernel.install")
            .unwrap();
        assert_eq!(kernel["available"], true);
        assert!(kernel["unavailable_reason"].is_null());
        let fields = kernel["parameters"].as_array().unwrap();
        let profile = fields.iter().find(|f| f["name"] == "profile").unwrap();
        assert_eq!(profile["choices"], serde_json::json!(["standard", "max"]));
        let version = fields.iter().find(|f| f["name"] == "version").unwrap();
        assert_eq!(version["default"], "");
        assert_eq!(version["required"], false);
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn tui_pty_start_language_switch_and_exit_restores_terminal() {
    tui_pty(None);
}

#[cfg(target_os = "linux")]
#[test]
fn tui_pty_cancels_running_task_from_logs_and_restores_terminal() {
    for exit_key in [&b"\x03"[..], &b"q"[..]] {
        tui_pty(Some(exit_key));
    }
}

#[cfg(target_os = "linux")]
fn tui_pty(exit_key: Option<&[u8]>) {
    use std::{
        fs::File,
        io::{Read, Write},
        os::fd::{AsRawFd, FromRawFd},
        os::unix::{fs::PermissionsExt, process::CommandExt},
        thread,
        time::{Duration, Instant},
    };
    let mut master = -1;
    let mut slave = -1;
    let size = libc::winsize {
        ws_row: 32,
        ws_col: 120,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    assert_eq!(
        unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                &size,
            )
        },
        0
    );
    let mut master = unsafe { File::from_raw_fd(master) };
    let mut slave = unsafe { File::from_raw_fd(slave) };
    let mut before = std::mem::MaybeUninit::<libc::termios>::uninit();
    assert_eq!(
        unsafe { libc::tcgetattr(slave.as_raw_fd(), before.as_mut_ptr()) },
        0
    );
    let before = unsafe { before.assume_init() };
    let temp = tempfile::tempdir().unwrap();
    let bin = temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    if exit_key.is_some() {
        let config = temp.path().join("config/cqs");
        fs::create_dir_all(&config).unwrap();
        // Target a stable category ID instead of depending on the default
        // category order, which may place a root-only action at this offset.
        fs::write(config.join("config.toml"), "category_order = ['ai']\n").unwrap();
    }
    fs::write(
        bin.join("curl"),
        r#"#!/usr/bin/python3
import os, signal, sys, time
from pathlib import Path
root = Path(os.environ['CQS_PTY_ROOT'])
root.joinpath('child.pid').write_text(str(os.getpid()))
def interrupted(*_):
    root.joinpath('child.cancelled').write_text('SIGINT')
    sys.exit(0)
signal.signal(signal.SIGINT, interrupted)
try:
    fd = os.open('/dev/tty', os.O_RDONLY | os.O_NONBLOCK)
except OSError:
    print('CQS_NO_CTTY', flush=True)
else:
    os.close(fd)
    print('CQS_HAS_CTTY', flush=True)
print('CQS_CANCEL_READY', flush=True)
time.sleep(8)
sys.exit(23)
"#,
    )
    .unwrap();
    fs::set_permissions(bin.join("curl"), fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = cli(temp.path());
    command
        .env("TERM", "xterm-256color")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("CQS_STATE_DIR", temp.path().join("state"))
        .env("CQS_PTY_ROOT", temp.path())
        .args(["--lang", "en-US"])
        .stdin(slave.try_clone().unwrap())
        .stdout(slave.try_clone().unwrap())
        .stderr(slave.try_clone().unwrap());
    // Model an actual SSH terminal: the TUI owns a controlling PTY.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    unsafe {
        libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
    }
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8192];
    let start = Instant::now();
    let mut switched = false;
    let mut quit = false;
    let mut started_task = false;
    let mut cursor_queries = 0;
    let ansi = regex::Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").unwrap();
    loop {
        match master.read(&mut buffer) {
            Ok(n) if n > 0 => bytes.extend_from_slice(&buffer[..n]),
            Ok(_) => (),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => (),
        }
        // A PTY transports bytes; emulate the terminal's standard cursor-position reply.
        let queries = bytes.windows(4).filter(|w| *w == b"\x1b[6n").count();
        while cursor_queries < queries {
            master.write_all(b"\x1b[1;1R").unwrap();
            cursor_queries += 1;
        }
        if !switched && bytes.windows(7).any(|w| w == b"CqShell") {
            master.write_all(b"l").unwrap();
            switched = true;
        }
        if switched
            && !quit
            && !started_task
            && ansi
                .replace_all(&String::from_utf8_lossy(&bytes), "")
                .contains("功能分类")
        {
            if exit_key.is_some() {
                // Jump from Overview to the first category (Agent tools via '1'),
                // run its first user action, and open the full logs before cancelling.
                master.write_all(b"1\r\x1bOQ").unwrap();
                started_task = true;
            } else {
                // Simulate SGR any-event mouse motion arriving right before and after `q`.
                master
                    .write_all(b"\x1b[<35;59;21M\x1b[<35;60;22Mq\x1b[<35;64;24M\x1b[<35;65;24M")
                    .unwrap();
                quit = true;
            }
        }
        if started_task && !quit && bytes.windows(16).any(|part| part == b"CQS_CANCEL_READY") {
            master.write_all(exit_key.unwrap()).unwrap();
            quit = true;
        }
        if let Some(status) = child.try_wait().unwrap() {
            while let Ok(n) = master.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..n]);
            }
            assert!(status.success(), "{}", String::from_utf8_lossy(&bytes));
            break;
        }
        if start.elapsed() > Duration::from_secs(10) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("TUI timeout: {}", String::from_utf8_lossy(&bytes));
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(switched && quit);
    if exit_key.is_none() {
        let preferences = temp.path().join("config/cqs/config.toml");
        let saved = fs::read_to_string(preferences).expect("language preference was saved");
        assert!(saved.contains("language = \"zh-CN\""), "{saved}");
        let restarted = cli(temp.path()).arg("--help").output().unwrap();
        assert!(restarted.status.success());
        assert!(String::from_utf8_lossy(&restarted.stdout).contains("服务器工具箱"));
    }
    if exit_key.is_some() {
        let pid = fs::read_to_string(temp.path().join("child.pid")).unwrap();
        assert!(
            !std::path::Path::new(&format!("/proc/{}", pid.trim())).exists(),
            "Cancelled command was not reaped"
        );
        assert_eq!(
            fs::read_to_string(temp.path().join("child.cancelled")).unwrap(),
            "SIGINT"
        );
        assert!(
            bytes.windows(11).any(|part| part == b"CQS_NO_CTTY"),
            "Captured command inherited the controlling terminal"
        );
    }
    let mut after = std::mem::MaybeUninit::<libc::termios>::uninit();
    assert_eq!(
        unsafe { libc::tcgetattr(slave.as_raw_fd(), after.as_mut_ptr()) },
        0
    );
    let after = unsafe { after.assume_init() };
    assert_eq!(
        after.c_lflag & (libc::ICANON | libc::ECHO),
        before.c_lflag & (libc::ICANON | libc::ECHO)
    );
    assert!(
        bytes.windows(8).any(|w| w == b"\x1b[?1003l")
            && bytes.windows(8).any(|w| w == b"\x1b[?1006l"),
        "TUI exit must disable SGR and any-event mouse tracking"
    );
    if exit_key.is_none() {
        assert!(
            !bytes.windows(9).any(|w| w == b"35;64;24M"),
            "Trailing mouse tracking sequences must not echo on exit"
        );
        unsafe {
            libc::fcntl(slave.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
        }
        let mut leaked = [0u8; 64];
        match slave.read(&mut leaked) {
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
            Ok(n) => panic!(
                "Unread input leaked to parent shell after TUI exit: {:?}",
                String::from_utf8_lossy(&leaked[..n])
            ),
            Err(err) => panic!("Unexpected PTY slave read error after TUI exit: {err}"),
        }
    }
}

#[test]
fn github_proxy_action_and_cli_overrides_validate_and_persist() {
    let temp = tempfile::tempdir().unwrap();
    let help = cli(temp.path()).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--gh-proxy"));

    // Invalid overrides fail with exit code 2 without creating any files.
    for args in [
        &["--gh-proxy", "http://gh-proxy.com/", "list"][..],
        &["--gh-proxy", "https://user@gh-proxy.com/", "list"],
        &["--gh-proxy", "https://gh-proxy.com/?k=v", "list"],
        &["--gh-proxy", "https:///gh-proxy.com/", "list"],
        &[
            "run",
            "github.proxy",
            "--yes",
            "--set",
            "gh_proxy_url=http://insecure.example/",
        ],
    ] {
        let out = cli(temp.path()).args(args).output().unwrap();
        assert!(!out.status.success(), "{args:?}");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    // Invalid env vars are also rejected unless overridden by `--gh-proxy off`.
    let bad_env = cli(temp.path())
        .env("GH_PROXY", "http://bad.example/")
        .arg("list")
        .output()
        .unwrap();
    assert_eq!(bad_env.status.code(), Some(2));
    let overridden = cli(temp.path())
        .env("GH_PROXY", "http://bad.example/")
        .args(["--gh-proxy", "off", "list"])
        .output()
        .unwrap();
    assert!(overridden.status.success());

    // Enabling `github.proxy` with defaults writes https://gh-proxy.com/ to config.toml.
    let enable = cli(temp.path())
        .args(["run", "github.proxy", "--yes"])
        .output()
        .unwrap();
    assert!(
        enable.status.success(),
        "{}",
        String::from_utf8_lossy(&enable.stderr)
    );
    let config_path = temp.path().join("config/cqs/config.toml");
    let saved = fs::read_to_string(&config_path).unwrap();
    assert!(saved.contains("github_proxy_enabled = true"), "{saved}");
    assert!(
        saved.contains("github_proxy = \"https://gh-proxy.com/\""),
        "{saved}"
    );

    // Disabling keeps the normalized custom URL for future re-enabling.
    let disable = cli(temp.path())
        .args([
            "run",
            "github.proxy",
            "--yes",
            "--set",
            "gh_proxy_state=off",
            "--set",
            "gh_proxy_url=https://mirror.example/gh",
        ])
        .output()
        .unwrap();
    assert!(
        disable.status.success(),
        "{}",
        String::from_utf8_lossy(&disable.stderr)
    );
    let saved = fs::read_to_string(&config_path).unwrap();
    assert!(saved.contains("github_proxy_enabled = false"), "{saved}");
    assert!(
        saved.contains("github_proxy = \"https://mirror.example/gh/\""),
        "{saved}"
    );
}

#[test]
fn terminal_preview_runs_read_only_across_single_and_gallery_modes() {
    let temp = tempfile::tempdir().unwrap();
    for (locale, expected_title, args) in [
        (
            "zh-CN",
            "终端提示符预览",
            &[
                "run",
                "terminal.preview",
                "--set",
                "style=box",
                "--set",
                "color=tokyo-night",
            ][..],
        ),
        (
            "en-US",
            "Terminal prompt style gallery",
            &[
                "run",
                "terminal.preview",
                "--set",
                "style=all",
                "--set",
                "color=catppuccin",
            ][..],
        ),
        (
            "en-US",
            "Terminal prompt palette gallery",
            &[
                "run",
                "terminal.preview",
                "--set",
                "style=ribbon",
                "--set",
                "color=all",
            ][..],
        ),
    ] {
        let out = cli(temp.path())
            .args(["--lang", locale])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains(expected_title), "{stdout}");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
    let bad = cli(temp.path())
        .args(["run", "terminal.preview", "--set", "style=nonexistent"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn docker_subcommand_help_is_bilingual_and_requires_tty_without_side_effects() {
    let temp = tempfile::tempdir().unwrap();
    for (locale, expected) in [("zh-CN", "Docker TUI"), ("en-US", "Docker TUI")] {
        let out = cli(temp.path())
            .args(["--lang", locale, "docker", "--help"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains(expected), "{stdout}");
        assert!(stdout.contains("--tab"), "{stdout}");
        assert!(stdout.contains("--embedded"), "{stdout}");
    }
    let no_tty = cli(temp.path())
        .args(["--lang", "en-US", "docker", "--tab", "compose"])
        .output()
        .unwrap();
    assert_eq!(no_tty.status.code(), Some(1));
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn mihomo_subcommand_help_is_bilingual_and_requires_tty_without_side_effects() {
    let temp = tempfile::tempdir().unwrap();
    for (locale, expected) in [("zh-CN", "Mihomo"), ("en-US", "Mihomo")] {
        let out = cli(temp.path())
            .args(["--lang", locale, "mihomo", "--help"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains(expected), "{stdout}");
        assert!(stdout.contains("--tab"), "{stdout}");
        assert!(stdout.contains("--embedded"), "{stdout}");
    }
    let bad_tab = cli(temp.path())
        .args(["--lang", "en-US", "mihomo", "--tab", "invalid-tab"])
        .output()
        .unwrap();
    assert_eq!(bad_tab.status.code(), Some(2));

    let no_tty = cli(temp.path())
        .args([
            "--lang",
            "en-US",
            "mihomo",
            "--tab",
            "proxies",
            "--embedded",
        ])
        .output()
        .unwrap();
    assert_eq!(no_tty.status.code(), Some(1));
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn update_subcommand_help_aliases_and_argument_validation_have_no_side_effects() {
    let temp = tempfile::tempdir().unwrap();
    for (locale, expected) in [
        ("zh-CN", "ZyphrZero/CqShell"),
        ("en-US", "ZyphrZero/CqShell"),
    ] {
        for sub in ["update", "self-update"] {
            let out = cli(temp.path())
                .args(["--lang", locale, sub, "--help"])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let stdout = String::from_utf8(out.stdout).unwrap();
            assert!(stdout.contains(expected), "{stdout}");
            assert!(stdout.contains("--check"), "{stdout}");
            assert!(stdout.contains("--version"), "{stdout}");
            assert!(stdout.contains("--force"), "{stdout}");
        }
    }

    // --json requires --check on update; --check conflicts with --force; invalid tags fail offline
    for args in [
        &["--json", "update"][..],
        &["update", "--check", "--force"],
        &["update", "--check", "--version", "not-a-semver"],
        &["run", "app.update", "--set", "version=v1.2.3/../bad"],
    ] {
        let out = cli(temp.path()).args(args).output().unwrap();
        assert!(!out.status.success(), "{args:?} should fail");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    // Both update actions appear in `cqs list --json` with bilingual metadata
    for locale in ["zh-CN", "en-US"] {
        let out = cli(temp.path())
            .args(["--lang", locale, "list", "--json"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let rows: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let rows = rows.as_array().unwrap();
        let check = rows
            .iter()
            .find(|r| r["id"] == "app.check_update")
            .expect("app.check_update");
        assert_eq!(check["group"], "app");
        assert_eq!(check["root"], false);
        assert_eq!(check["mutates"], false);
        let update = rows
            .iter()
            .find(|r| r["id"] == "app.update")
            .expect("app.update");
        assert_eq!(update["group"], "app");
        assert_eq!(update["root"], false);
        assert_eq!(update["mutates"], true);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn tui_exits_promptly_when_pty_disconnects() {
    use std::{
        fs::File,
        io::{Read, Write},
        os::fd::{AsRawFd, FromRawFd},
        os::unix::process::CommandExt,
        thread,
        time::{Duration, Instant},
    };

    #[derive(Debug)]
    enum Scenario {
        MidStartupNoSighup,
        ActiveLoopDropOnly,
        ActiveLoopWithSighup,
    }

    for scenario in [
        Scenario::MidStartupNoSighup,
        Scenario::ActiveLoopDropOnly,
        Scenario::ActiveLoopWithSighup,
    ] {
        let mut master_fd = -1;
        let mut slave_fd = -1;
        let size = libc::winsize {
            ws_row: 32,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        assert_eq!(
            unsafe {
                libc::openpty(
                    &mut master_fd,
                    &mut slave_fd,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    &size,
                )
            },
            0
        );
        unsafe {
            libc::fcntl(master_fd, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(slave_fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        let mut master = unsafe { File::from_raw_fd(master_fd) };
        let slave = unsafe { File::from_raw_fd(slave_fd) };
        let temp = tempfile::tempdir().unwrap();

        let mut command = cli(temp.path());
        command
            .env("TERM", "xterm-256color")
            .args(["--lang", "en-US", "--theme", "plain"])
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave.try_clone().unwrap());
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn().unwrap();
        // Close parent's copy of slave FD so closing master immediately triggers kernel POLLHUP!
        drop(slave);
        unsafe {
            libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
        }

        match scenario {
            Scenario::MidStartupNoSighup => {
                thread::sleep(Duration::from_millis(150));
                drop(master);
            }
            Scenario::ActiveLoopDropOnly | Scenario::ActiveLoopWithSighup => {
                let mut bytes = Vec::new();
                let mut buf = [0u8; 8192];
                let mut cpr_replied = 0usize;
                let mut osc_replied = 0usize;
                let ready_deadline = Instant::now() + Duration::from_secs(6);
                while Instant::now() < ready_deadline {
                    match master.read(&mut buf) {
                        Ok(n) if n > 0 => bytes.extend_from_slice(&buf[..n]),
                        _ => {}
                    }
                    let osc_cnt = bytes.windows(6).filter(|w| *w == b"\x1b]11;?").count();
                    while osc_replied < osc_cnt {
                        let _ = master.write_all(b"\x1b]11;rgb:0000/0000/0000\x07\x1b[?1;2c");
                        osc_replied += 1;
                    }
                    let cpr_cnt = bytes.windows(4).filter(|w| *w == b"\x1b[6n").count();
                    while cpr_replied < cpr_cnt {
                        let _ = master.write_all(b"\x1b[1;1R");
                        cpr_replied += 1;
                    }
                    if bytes.windows(7).any(|w| w == b"CqShell") {
                        break;
                    }
                    thread::sleep(Duration::from_millis(15));
                }
                assert!(
                    bytes.windows(7).any(|w| w == b"CqShell"),
                    "TUI did not finish initial render before hangup test"
                );
                if matches!(scenario, Scenario::ActiveLoopWithSighup) {
                    unsafe {
                        libc::kill(child.id() as libc::pid_t, libc::SIGHUP);
                    }
                }
                drop(master);
            }
        }

        let exit_deadline = Instant::now() + Duration::from_secs(4);
        let exited = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if Instant::now() >= exit_deadline {
                let pid = child.id();
                let mut diag = format!("scenario={scenario:?} pid={pid}");
                if let Ok(entries) = fs::read_dir(format!("/proc/{pid}/task")) {
                    for ent in entries.flatten() {
                        let p = ent.path();
                        let wc = fs::read_to_string(p.join("wchan")).unwrap_or_default();
                        let sc = fs::read_to_string(p.join("syscall")).unwrap_or_default();
                        let st = fs::read_to_string(p.join("stat")).unwrap_or_default();
                        diag.push_str(&format!(
                            "\n  tid={:?} wchan={} sc={} stat={}",
                            ent.file_name(),
                            wc.trim(),
                            sc.trim(),
                            st.trim()
                        ));
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                panic!("cqs hung/spun after PTY disconnect: {diag}");
            }
            thread::sleep(Duration::from_millis(25));
        };
        assert!(
            exited.is_some(),
            "cqs hung/spun after PTY disconnect instead of exiting promptly"
        );
    }
}

#[test]
fn no_mouse_flag_is_documented_in_bilingual_help() {
    let temp = tempfile::tempdir().unwrap();
    for (locale, expected) in [
        ("en-US", "Disable terminal mouse capture"),
        ("zh-CN", "禁用终端鼠标捕获"),
    ] {
        let out = cli(temp.path())
            .args(["--lang", locale, "--help"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains("--no-mouse"), "{stdout}");
        assert!(stdout.contains(expected), "{stdout}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn tui_pty_handles_ctrl_h_backspace_bracketed_paste_and_right_click_release() {
    use std::{
        fs::File,
        io::{Read, Write},
        os::fd::{AsRawFd, FromRawFd},
        os::unix::process::CommandExt,
        thread,
        time::{Duration, Instant},
    };

    let run_pty_session = |extra_args: &[&str], exercise_paste_flow: bool| -> (Vec<u8>, String) {
        let mut master = -1;
        let mut slave = -1;
        let size = libc::winsize {
            ws_row: 36,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        assert_eq!(
            unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    &size,
                )
            },
            0
        );
        for fd in [master, slave] {
            unsafe {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                assert!(flags >= 0);
                assert_eq!(libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC), 0);
            }
        }
        let mut master = unsafe { File::from_raw_fd(master) };
        let slave = unsafe { File::from_raw_fd(slave) };

        let temp = tempfile::tempdir().unwrap();
        let mut command = cli(temp.path());
        command
            .env("TERM", "xterm-256color")
            .env("CQS_STATE_DIR", temp.path().join("state"))
            .args(["--lang", "en-US"])
            .args(extra_args)
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave.try_clone().unwrap());
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn().unwrap();
        drop(slave);
        unsafe {
            libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
        }

        let mut bytes = Vec::new();
        let mut buf = [0u8; 8192];
        let mut cpr_replied = 0usize;
        let mut osc_replied = 0usize;
        let mut stage = 0u8;
        let mut stage_mark = 0usize;
        let ansi = regex::Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);

        loop {
            match master.read(&mut buf) {
                Ok(n) if n > 0 => bytes.extend_from_slice(&buf[..n]),
                _ => {}
            }
            let osc_cnt = bytes.windows(6).filter(|w| *w == b"\x1b]11;?").count();
            while osc_replied < osc_cnt {
                let _ = master.write_all(b"\x1b]11;rgb:0000/0000/0000\x07\x1b[?1;2c");
                osc_replied += 1;
            }
            let cpr_cnt = bytes.windows(4).filter(|w| *w == b"\x1b[6n").count();
            while cpr_replied < cpr_cnt {
                let _ = master.write_all(b"\x1b[1;1R");
                cpr_replied += 1;
            }

            let plain = ansi
                .replace_all(&String::from_utf8_lossy(&bytes), "")
                .into_owned();
            let delta_plain = ansi
                .replace_all(&String::from_utf8_lossy(&bytes[stage_mark..]), "")
                .into_owned();
            if !exercise_paste_flow {
                if stage == 0 && plain.contains("CqShell") {
                    master.write_all(b"q").unwrap();
                    stage = 1;
                }
            } else {
                match stage {
                    0 if plain.contains("CqShell") => {
                        // Open Command Palette.
                        stage_mark = bytes.len();
                        master.write_all(b"/").unwrap();
                        stage = 1;
                    }
                    1 if delta_plain.contains("Type a name or action ID") => {
                        // Bracketed paste into Command Palette with trailing CRLF must insert text
                        // without submitting on CRLF.
                        stage_mark = bytes.len();
                        master
                            .write_all(b"\x1b[200~clash.sub.add\r\n\x1b[201~")
                            .unwrap();
                        stage = 2;
                    }
                    2 if delta_plain.contains("clash.sub.add") => {
                        // Press Enter to open the `clash.sub.add` Form (exact Issue #1 workflow).
                        stage_mark = bytes.len();
                        master.write_all(b"\r").unwrap();
                        stage = 3;
                    }
                    3 if delta_plain.contains("cqs run clash.sub.add") => {
                        // Type "myx" into `name`, delete 'x' with raw ASCII BS 0x08 (^H), Tab to `url`,
                        // and right-click inside the centered Form modal (SGR 1-based col=60, row=18).
                        stage_mark = bytes.len();
                        master
                            .write_all(b"myx\x08\t\x1b[<2;60;18M\x1b[<2;60;18m")
                            .unwrap();
                        stage = 4;
                    }
                    4 if bytes[stage_mark..].windows(8).any(|w| w == b"\x1b[?1000l")
                        && delta_plain.contains("Mouse paused: right-click to paste") =>
                    {
                        // Simulate MobaXterm native right-click paste of a Clash subscription URL
                        // wrapped in Bracketed Paste with trailing CRLF.
                        stage_mark = bytes.len();
                        master
                            .write_all(b"\x1b[200~https://example.com/sub\r\n\x1b[201~")
                            .unwrap();
                        stage = 5;
                    }
                    5 if delta_plain.contains("https://example.com/sub")
                        && delta_plain.contains("--set url=https://example.com/sub")
                        && bytes[stage_mark..].windows(8).any(|w| w == b"\x1b[?1000h") =>
                    {
                        // Exit cleanly via Ctrl+C (avoids Esc+q being parsed as Alt+q).
                        master.write_all(b"\x03").unwrap();
                        stage = 6;
                    }
                    _ => {}
                }
            }

            if let Some(status) = child.try_wait().unwrap() {
                while let Ok(n) = master.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buf[..n]);
                }
                assert!(status.success(), "{}", String::from_utf8_lossy(&bytes));
                let final_plain = ansi
                    .replace_all(&String::from_utf8_lossy(&bytes), "")
                    .into_owned();
                return (bytes, final_plain);
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("PTY paste test timed out at stage {stage}: {delta_plain}");
            }
            thread::sleep(Duration::from_millis(15));
        }
    };

    // 1. Default mode: enables bracketed paste + mouse capture, handles 0x08 (^H) backspace,
    // releases mouse on right-click, pastes via bracketed paste, resumes mouse, and disables both on exit.
    let (bytes, plain) = run_pty_session(&[], true);
    assert!(
        bytes.windows(8).any(|w| w == b"\x1b[?2004h"),
        "TUI startup must enable bracketed paste"
    );
    assert!(
        bytes.windows(8).any(|w| w == b"\x1b[?2004l"),
        "TUI exit must disable bracketed paste"
    );
    assert!(
        plain.contains("name=my --set url=https://example.com/sub"),
        "Expected Ctrl+H backspace ('myx' -> 'my') + pasted URL in form preview:\n{plain}"
    );

    // 2. `--no-mouse` mode: enables bracketed paste, never enables mouse capture.
    let (no_mouse_bytes, _) = run_pty_session(&["--no-mouse"], false);
    assert!(
        no_mouse_bytes.windows(8).any(|w| w == b"\x1b[?2004h"),
        "`--no-mouse` must still enable bracketed paste"
    );
    assert!(
        !no_mouse_bytes.windows(8).any(|w| w == b"\x1b[?1000h")
            && !no_mouse_bytes.windows(8).any(|w| w == b"\x1b[?1006h"),
        "`--no-mouse` must not enable terminal mouse capture"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn tui_pty_downgrades_truecolor_for_xshell_and_preserves_truecolor_when_probed() {
    use std::{
        fs::File,
        io::{Read, Write},
        os::fd::{AsRawFd, FromRawFd},
        os::unix::process::CommandExt,
        thread,
        time::{Duration, Instant},
    };

    #[derive(Clone, Copy)]
    enum ReplyMode {
        /// Xshell 8 default (`Use true color` unchecked): ignores DECRQSS, replies only to DA1.
        Da1Only,
        /// Modern TrueColor terminal over SSH (no `COLORTERM`): replies to DECRQSS with 48;2;1;2;3 + DA1.
        DecrqssTrueColor,
        /// Static env override (`COLORTERM=truecolor`): no DECRQSS probe needed.
        EnvTrueColor,
    }

    let run_case = |term_val: &str, colorterm: Option<&str>, mode: ReplyMode| -> Vec<u8> {
        let mut master = -1;
        let mut slave = -1;
        let size = libc::winsize {
            ws_row: 36,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        assert_eq!(
            unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    &size,
                )
            },
            0
        );
        for fd in [master, slave] {
            unsafe {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                assert!(flags >= 0);
                assert_eq!(libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC), 0);
            }
        }
        let mut master = unsafe { File::from_raw_fd(master) };
        let slave = unsafe { File::from_raw_fd(slave) };

        let temp = tempfile::tempdir().unwrap();
        let mut command = cli(temp.path());
        command
            .env_remove("COLORTERM")
            .env_remove("CQS_COLOR")
            .env_remove("NO_COLOR")
            .env_remove("TERM_PROGRAM")
            .env_remove("WT_SESSION")
            .env("TERM", term_val)
            .env("CQS_STATE_DIR", temp.path().join("state"))
            .args(["--lang", "en-US"])
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave.try_clone().unwrap());
        if let Some(ct) = colorterm {
            command.env("COLORTERM", ct);
        }
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn().unwrap();
        drop(slave);
        unsafe {
            libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
        }

        let mut bytes = Vec::new();
        let mut buf = [0u8; 8192];
        let mut osc_replied = 0usize;
        let mut decrqss_replied = 0usize;
        let mut cpr_replied = 0usize;
        let mut quit_sent = false;
        let deadline = Instant::now() + Duration::from_secs(10);

        loop {
            match master.read(&mut buf) {
                Ok(n) if n > 0 => bytes.extend_from_slice(&buf[..n]),
                _ => {}
            }
            // Reply only to DA1 for OSC 11 (simulating Xshell 8 which does not reply to OSC 11).
            let osc_cnt = bytes.windows(6).filter(|w| *w == b"\x1b]11;?").count();
            while osc_replied < osc_cnt {
                let _ = master.write_all(b"\x1b[?1;2c");
                osc_replied += 1;
            }
            // Reply to DECRQSS probe (`ESC P $ q m ESC \`) according to terminal profile.
            let decrqss_cnt = bytes.windows(7).filter(|w| *w == b"\x1bP$qm\x1b\\").count();
            while decrqss_replied < decrqss_cnt {
                match mode {
                    ReplyMode::Da1Only => {
                        let _ = master.write_all(b"\x1b[?1;2c");
                    }
                    ReplyMode::DecrqssTrueColor => {
                        let _ = master.write_all(b"\x1bP1$r0;48;2;1;2;3m\x1b\\\x1b[?1;2c");
                    }
                    ReplyMode::EnvTrueColor => {
                        panic!("COLORTERM=truecolor should skip DECRQSS probe");
                    }
                }
                decrqss_replied += 1;
            }
            let cpr_cnt = bytes.windows(4).filter(|w| *w == b"\x1b[6n").count();
            while cpr_replied < cpr_cnt {
                let _ = master.write_all(b"\x1b[1;1R");
                cpr_replied += 1;
            }
            if !quit_sent && bytes.windows(7).any(|w| w == b"CqShell") {
                master.write_all(b"q").unwrap();
                quit_sent = true;
            }
            if let Some(status) = child.try_wait().unwrap() {
                while let Ok(n) = master.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buf[..n]);
                }
                assert!(status.success(), "{}", String::from_utf8_lossy(&bytes));
                return bytes;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("PTY color capability test timed out");
            }
            thread::sleep(Duration::from_millis(15));
        }
    };

    fn alt_screen_slice(bytes: &[u8]) -> &[u8] {
        let start = bytes
            .windows(8)
            .position(|w| w == b"\x1b[?1049h")
            .expect("TUI must enter alternate screen");
        &bytes[start..]
    }

    // 1. Xshell 8 default (`TERM=xterm`, no `COLORTERM`, no DECRQSS truecolor):
    // MUST emit ZERO 24-bit RGB sequences after entering alternate screen, using 256-color instead.
    for term_val in ["xterm", "xterm-256color"] {
        let bytes = run_case(term_val, None, ReplyMode::Da1Only);
        let screen = alt_screen_slice(&bytes);
        assert!(
            !screen.windows(7).any(|w| w == b"\x1b[38;2;")
                && !screen.windows(7).any(|w| w == b"\x1b[48;2;"),
            "Xshell ({term_val}) without truecolor must not receive 24-bit RGB SGR sequences"
        );
        assert!(
            screen.windows(7).any(|w| w == b"\x1b[38;5;")
                || screen.windows(7).any(|w| w == b"\x1b[48;5;"),
            "Xshell ({term_val}) should render cleanly with xterm 256-color sequences"
        );
    }

    // 2. TrueColor terminal over SSH (stripped `COLORTERM`, replies to DECRQSS): preserves 24-bit RGB.
    let probed = run_case("xterm-256color", None, ReplyMode::DecrqssTrueColor);
    let probed_screen = alt_screen_slice(&probed);
    assert!(
        probed_screen.windows(7).any(|w| w == b"\x1b[38;2;")
            || probed_screen.windows(7).any(|w| w == b"\x1b[48;2;"),
        "Probed TrueColor terminal must retain 24-bit RGB rendering"
    );

    // 3. Explicit `COLORTERM=truecolor` skips probe and emits full 24-bit RGB.
    let env_tc = run_case("xterm", Some("truecolor"), ReplyMode::EnvTrueColor);
    let env_screen = alt_screen_slice(&env_tc);
    assert!(
        env_screen.windows(7).any(|w| w == b"\x1b[38;2;")
            || env_screen.windows(7).any(|w| w == b"\x1b[48;2;"),
        "COLORTERM=truecolor must retain 24-bit RGB rendering"
    );
}
