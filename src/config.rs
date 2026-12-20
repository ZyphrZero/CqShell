use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub language: Option<String>,
    pub locale_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub category_order: Vec<String>,
    /// Saved color palette (theme) ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Saved UI style ID (`None` or `"auto"` follows the active palette's default style).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Terminal background detection; `None` means enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect_background: Option<bool>,
    /// Terminal mouse capture in TUI; `None` means enabled (`false` keeps native right-click paste/selection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse_capture: Option<bool>,
    /// Keep terminal canvas transparent instead of painting layered background fills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparent_bg: Option<bool>,
    /// Disable transition/shimmer animations for weak SSH links or reduced motion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduced_motion: Option<bool>,
    /// UI touch / layout density preference (`None` or `"auto"`, `"compact"`, `"touch"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_density: Option<String>,
    /// Remember user's sidebar collapsed preference on wide/medium viewports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_collapsed: Option<bool>,
    /// Enable GitHub China acceleration proxy for GitHub API/release/raw downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_proxy_enabled: Option<bool>,
    /// Saved HTTPS prefix for GitHub acceleration proxy (defaults to `https://gh-proxy.com/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_proxy: Option<String>,
    /// Mask the Mihomo outbound IP address in the Mihomo TUI workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clash_hide_ip: Option<bool>,
    /// Preferred order of Mihomo service check targets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clash_service_order: Vec<String>,
    /// Disabled Mihomo service check target IDs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clash_disabled_services: Vec<String>,
    /// Policy for closing stale connections when switching a Mihomo proxy group node (`group`/`all`/`off`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clash_close_conns_on_switch: Option<String>,
}

impl Preferences {
    pub fn read(path: &Path, explicit: bool) -> Result<Self> {
        match fs::read_to_string(path) {
            // Syntax errors, wrong value types and unknown keys are all
            // configuration errors of this file, like an unreadable file.
            Ok(s) => toml::from_str(&s)
                .map_err(|e| Error::new("error.config", format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !explicit => Ok(Self::default()),
            Err(e) => Err(Error::new(
                "error.config",
                format!("{}: {e}", path.display()),
            )),
        }
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let contents = toml::to_string(self)?;
        crate::storage::atomic_write(path, contents.as_bytes(), 0o600)
    }
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub state: PathBuf,
    pub preferences: PathBuf,
    /// Theme_Directory: `themes` next to the default config.toml.
    pub themes: PathBuf,
    pub terminal: PathBuf,
    pub bashrc: PathBuf,
    pub zshrc: PathBuf,
    pub bbr: PathBuf,
    pub tcp: PathBuf,
    pub kernel_lock: PathBuf,
    pub kernel_backup: PathBuf,
    pub boot: PathBuf,
    pub install: PathBuf,
    pub ssh: PathBuf,
    pub docker: PathBuf,
    pub clash_home: PathBuf,
    pub clash_data: PathBuf,
    pub clash_resources: PathBuf,
    pub clash_binary: PathBuf,
    pub clash_config: PathBuf,
    pub clash_mixin: PathBuf,
    pub clash_runtime: PathBuf,
    pub clash_profiles: PathBuf,
    pub clash_pid: PathBuf,
    pub clash_pid_start: PathBuf,
    pub clash_log: PathBuf,
    pub clash_lock: PathBuf,
}

fn env_path(name: &str, default: PathBuf) -> PathBuf {
    env::var_os(name)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or(default)
}

impl Paths {
    pub fn from_env() -> Result<Self> {
        let home = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .ok_or_else(|| Error::new("error.config", "HOME"))?;
        let config = env_path("XDG_CONFIG_HOME", home.join(".config")).join("cqs");
        let clash_home = env_path(
            "CQS_CLASH_HOME",
            env_path("XDG_DATA_HOME", home.join(".local/share")).join("cqs/clash"),
        );
        let clash_data = env_path("CQS_CLASH_DATA_DIR", clash_home.join("data"));
        let clash_resources = env_path("CQS_CLASH_RESOURCES_DIR", clash_home.join("resources"));
        let clash_binary = env_path("CQS_CLASH_BINARY", clash_home.join("bin").join("mihomo"));
        Ok(Self {
            state: env_path(
                "CQS_STATE_DIR",
                env_path("XDG_STATE_HOME", home.join(".local/state")).join("cqs"),
            ),
            preferences: config.join("config.toml"),
            themes: config.join("themes"),
            terminal: env_path("CQS_TERMINAL_CONFIG", config.join("terminal.toml")),
            bashrc: home.join(".bashrc"),
            zshrc: env_path("ZDOTDIR", home.clone()).join(".zshrc"),
            bbr: env_path("CQS_BBR_CONFIG", "/etc/sysctl.d/99-cqs-bbr.conf".into()),
            tcp: env_path("CQS_TCP_CONFIG", "/etc/sysctl.d/99-cqs-tcp.conf".into()),
            kernel_lock: env_path("CQS_KERNEL_LOCK", "/run/lock/cqs-bbrv3.lock".into()),
            kernel_backup: env_path("CQS_KERNEL_BACKUP", "/var/backups/cqs-bbrv3".into()),
            boot: "/boot".into(),
            install: env_path("CQS_INSTALL_PATH", "/usr/local/bin/cqs".into()),
            ssh: "/etc/ssh/sshd_config".into(),
            docker: "/etc/docker/daemon.json".into(),
            clash_config: env_path("CQS_CLASH_CONFIG", clash_data.join("config.yaml")),
            clash_mixin: env_path("CQS_CLASH_MIXIN", clash_data.join("mixin.yaml")),
            clash_runtime: env_path("CQS_CLASH_RUNTIME", clash_data.join("runtime.yaml")),
            clash_profiles: env_path("CQS_CLASH_PROFILES", clash_data.join("profiles.yaml")),
            clash_pid: env_path("CQS_CLASH_PID", clash_data.join("mihomo.pid")),
            clash_pid_start: env_path("CQS_CLASH_PID_START", clash_data.join("mihomo.start")),
            clash_log: env_path("CQS_CLASH_LOG", clash_data.join("mihomo.log")),
            clash_lock: env_path("CQS_CLASH_LOCK", clash_data.join("clash.lock")),
            clash_home,
            clash_data,
            clash_resources,
            clash_binary,
            home,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Reorderable_Category IDs: every category except `optimization`.
    const REORDERABLE: [&str; 11] = [
        "system", "network", "kernel", "ssh", "docker", "tools", "ai", "terminal", "tests", "app",
        "clash",
    ];

    fn read_text(text: &str) -> Result<Preferences> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.toml");
        fs::write(&path, text).unwrap();
        Preferences::read(&path, true)
    }

    fn preferences() -> impl Strategy<Value = Preferences> {
        let language =
            prop::option::of(prop_oneof![Just("zh-CN"), Just("en-US")].prop_map(String::from));
        let locale_dir = prop::option::of("\\PC{1,64}".prop_map(PathBuf::from));
        let category_order = prop_oneof![
            Just(Vec::new()),
            Just(REORDERABLE.map(String::from).to_vec()).prop_shuffle(),
        ];
        let theme = prop::option::of("[A-Za-z0-9_-]{1,32}");
        let style = prop::option::of(
            prop_oneof![
                Just("auto"),
                Just("rounded"),
                Just("bento"),
                Just("editorial"),
                Just("hud"),
                Just("studio"),
                Just("atelier"),
                Just("heavy"),
                Just("ascii"),
            ]
            .prop_map(String::from),
        );
        let detect_background = prop::option::of(any::<bool>());
        let mouse_capture = prop::option::of(any::<bool>());
        let transparent_bg = prop::option::of(any::<bool>());
        let reduced_motion = prop::option::of(any::<bool>());
        let ui_density = prop::option::of(
            prop_oneof![Just("auto"), Just("compact"), Just("touch")].prop_map(String::from),
        );
        let sidebar_collapsed = prop::option::of(any::<bool>());
        let github_proxy_enabled = prop::option::of(any::<bool>());
        let github_proxy = prop::option::of(
            prop_oneof![
                Just("https://gh-proxy.com/"),
                Just("https://mirror.example/gh/"),
            ]
            .prop_map(String::from),
        );
        let clash_hide_ip = prop::option::of(any::<bool>());
        let clash_service_order = prop_oneof![
            Just(Vec::new()),
            Just(vec!["google".into(), "chatgpt".into(), "claude".into()]),
        ];
        let clash_disabled_services = prop_oneof![
            Just(Vec::new()),
            Just(vec!["tiktok".into(), "bilibili".into()]),
        ];
        let clash_close_conns_on_switch = prop::option::of(
            prop_oneof![Just("group"), Just("all"), Just("off")].prop_map(String::from),
        );
        (
            (
                language,
                locale_dir,
                category_order,
                theme,
                style,
                detect_background,
                mouse_capture,
                transparent_bg,
            ),
            (
                reduced_motion,
                ui_density,
                sidebar_collapsed,
                github_proxy_enabled,
                github_proxy,
                clash_hide_ip,
                clash_service_order,
                clash_disabled_services,
                clash_close_conns_on_switch,
            ),
        )
            .prop_map(
                |(
                    (
                        language,
                        locale_dir,
                        category_order,
                        theme,
                        style,
                        detect_background,
                        mouse_capture,
                        transparent_bg,
                    ),
                    (
                        reduced_motion,
                        ui_density,
                        sidebar_collapsed,
                        github_proxy_enabled,
                        github_proxy,
                        clash_hide_ip,
                        clash_service_order,
                        clash_disabled_services,
                        clash_close_conns_on_switch,
                    ),
                )| Preferences {
                    language,
                    locale_dir,
                    category_order,
                    theme,
                    style,
                    detect_background,
                    mouse_capture,
                    transparent_bg,
                    reduced_motion,
                    ui_density,
                    sidebar_collapsed,
                    github_proxy_enabled,
                    github_proxy,
                    clash_hide_ip,
                    clash_service_order,
                    clash_disabled_services,
                    clash_close_conns_on_switch,
                },
            )
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        // Feature: tui-redesign, Property 2: Preferences 往返
        /// **Validates: Requirements 24.5, 24.6**
        #[test]
        fn preferences_round_trip(p in preferences()) {
            let text = toml::to_string(&p)?;
            prop_assert_eq!(toml::from_str::<Preferences>(&text)?, p);
        }
    }

    #[test]
    fn new_keys_with_wrong_types_are_config_errors() {
        for text in [
            "theme = 1\n",
            "detect_background = \"yes\"\n",
            "mouse_capture = \"no\"\n",
            "github_proxy_enabled = \"on\"\n",
            "github_proxy = 42\n",
            "ui_density = true\n",
        ] {
            let error = read_text(text).unwrap_err();
            assert_eq!(error.key, "error.config", "{text}");
        }
    }

    #[test]
    fn unknown_keys_are_still_rejected() {
        let error = read_text("language = \"en-US\"\ncolour = \"blue\"\n").unwrap_err();
        assert_eq!(error.key, "error.config");
        assert!(error.detail.contains("colour"), "{}", error.detail);
    }

    #[test]
    fn legacy_config_without_new_keys_still_loads() {
        let preferences = read_text(
            "language = \"zh-CN\"\nlocale_dir = \"/opt/locales\"\ncategory_order = [\"kernel\", \"system\"]\n",
        )
        .unwrap();
        assert_eq!(
            preferences,
            Preferences {
                language: Some("zh-CN".into()),
                locale_dir: Some("/opt/locales".into()),
                category_order: vec!["kernel".into(), "system".into()],
                theme: None,
                style: None,
                detect_background: None,
                mouse_capture: None,
                transparent_bg: None,
                reduced_motion: None,
                ui_density: None,
                sidebar_collapsed: None,
                github_proxy_enabled: None,
                github_proxy: None,
                clash_hide_ip: None,
                clash_service_order: Vec::new(),
                clash_disabled_services: Vec::new(),
                clash_close_conns_on_switch: None,
            }
        );
    }

    #[test]
    fn new_keys_are_read_and_unset_keys_are_not_written() {
        let preferences = read_text("theme = \"nord\"\ndetect_background = false\n").unwrap();
        assert_eq!(preferences.theme.as_deref(), Some("nord"));
        assert_eq!(preferences.detect_background, Some(false));
        assert_eq!(toml::to_string(&Preferences::default()).unwrap(), "");
    }

    #[test]
    fn theme_directory_sits_next_to_the_default_config() {
        let paths = Paths::from_env().unwrap();
        assert_eq!(paths.themes, paths.preferences.with_file_name("themes"));
    }
}
