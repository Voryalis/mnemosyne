use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    io::Read,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preference {
    AquaGraphite,
    ObsidianGraphite,
    #[default]
    Nivoryth,
    System,
}

impl Preference {
    pub const ALL: [Self; 4] = [
        Self::Nivoryth,
        Self::AquaGraphite,
        Self::ObsidianGraphite,
        Self::System,
    ];
}

impl std::fmt::Display for Preference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AquaGraphite => "Aqua Graphite",
            Self::ObsidianGraphite => "Obsidian Graphite",
            Self::Nivoryth => "Nivoryth",
            Self::System => "Follow system",
        })
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub theme: Preference,
    pub jar: String,
    pub user: String,
    pub groups: String,
    pub proxy: String,
    pub manual_start: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chatgpt: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub maintenance_dir: String,
}

pub fn config_path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
        .map(|path| path.join("mnemosyne-desktop/settings.json"))
}

impl Config {
    pub fn connect_on_launch(&self) -> bool {
        !self.manual_start
            && !self.jar.is_empty()
            && (!self.user.is_empty() || !self.groups.is_empty())
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        match check_private(path, false) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        }
        check_private(path.parent().ok_or(io::ErrorKind::InvalidInput)?, true)?;
        let mut bytes = Vec::new();
        fs::File::open(path)?.take(16_385).read_to_end(&mut bytes)?;
        if bytes.len() > 16_384 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let config: Self =
            serde_json::from_slice(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        config.validate().map_err(|_| io::ErrorKind::InvalidData)?;
        Ok(config)
    }

    pub fn save_backend(mut self, path: &Path) -> io::Result<()> {
        Self::update(path, |stored| {
            self.theme = stored.theme;
            self.chatgpt = stored.chatgpt;
            self
        })
    }

    pub fn save_chatgpt(path: &Path, enabled: bool) -> io::Result<()> {
        Self::update(path, |mut stored| {
            stored.chatgpt = enabled;
            stored
        })
    }

    pub fn save_theme(path: &Path, theme: Preference) -> io::Result<()> {
        Self::update(path, |mut stored| {
            stored.theme = theme;
            stored
        })
    }

    fn update(path: &Path, edit: impl FnOnce(Self) -> Self) -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        private_directory(parent)?;
        let _lock = write_lock(parent)?;
        let updated = edit(Self::load(path)?);
        updated.validate().map_err(|_| io::ErrorKind::InvalidData)?;
        let file = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(file.as_file(), &updated)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        fs::File::open(parent)?.sync_all()
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if [
            &self.jar,
            &self.user,
            &self.groups,
            &self.proxy,
            &self.maintenance_dir,
        ]
        .into_iter()
        .any(|value| value.len() > 2048 || value.chars().any(char::is_control))
        {
            return Err("Settings must be single-line values of at most 2048 bytes.");
        }
        if !self.maintenance_dir.is_empty() && !Path::new(&self.maintenance_dir).is_absolute() {
            return Err("Use an absolute path for the private maintenance directory.");
        }
        if !self.jar.is_empty() && !Path::new(&self.jar).is_absolute() {
            return Err("Use an absolute backend JAR path.");
        }
        if !self.user.is_empty() && self.user != "auto" && !numeric_id(&self.user) {
            return Err("Enter a numeric personal library ID or auto.");
        }
        if !self.groups.is_empty()
            && self.groups != "auto"
            && !self.groups.split(',').all(numeric_id)
        {
            return Err("Enter comma-separated numeric group IDs or auto.");
        }
        if !self.proxy.is_empty() && !valid_proxy(&self.proxy) {
            return Err("Use an http, socks5 or socks5h endpoint with a host and port.");
        }
        Ok(())
    }
}

fn write_lock(parent: &Path) -> io::Result<fs::File> {
    let path = parent.join("settings.lock");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)?;
    check_private(&path, false)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(fs::TryLockError::WouldBlock) => return Err(io::ErrorKind::TimedOut.into()),
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
    }
}

pub fn private_directory(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    check_private(path, true)
}

pub fn check_private(path: &Path, directory: bool) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    let valid_kind = if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    };
    if valid_kind && meta.permissions().mode() & 0o077 == 0 {
        Ok(())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

fn numeric_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 20
        && !id.starts_with('0')
        && id.bytes().all(|value| value.is_ascii_digit())
}

fn valid_proxy(proxy: &str) -> bool {
    let Some((scheme, authority)) = proxy.split_once("://") else {
        return false;
    };
    matches!(scheme, "http" | "socks5" | "socks5h")
        && !authority.contains(['/', '@', '?', '#', '\\', '%'])
        && url::Url::parse(proxy).is_ok_and(|url| {
            url.host().is_some()
                && authority
                    .rsplit_once(':')
                    .is_some_and(|(_, port)| port.parse::<u16>().is_ok_and(|port| port > 0))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_saved_profile_with_routes_can_connect_on_launch() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("desktop/settings.json");
        let mut config = Config::load(&path).unwrap();
        assert!(!config.connect_on_launch());
        config.groups = "auto".into();
        assert!(!config.connect_on_launch());
        config.jar = "/saved/backend.jar".into();
        config.groups.clear();
        assert!(!config.connect_on_launch());
        config.user = "42".into();
        assert!(config.connect_on_launch());
        config.manual_start = true;
        config.save_backend(&path).unwrap();
        Config::save_theme(&path, Preference::System).unwrap();
        assert!(!Config::load(&path).unwrap().connect_on_launch());
    }

    #[test]
    fn defaults_to_nivoryth_and_persists_every_preference() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("desktop/config.json");
        assert_eq!(Config::load(&path).unwrap().theme, Preference::Nivoryth);
        for theme in Preference::ALL {
            Config::save_theme(&path, theme).unwrap();
            assert_eq!(Config::load(&path).unwrap().theme, theme);
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn backend_and_theme_writes_keep_each_others_newer_settings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("desktop/settings.json");
        let stale = Config::load(&path).unwrap();
        assert!(!stale.chatgpt);
        Config::save_chatgpt(&path, true).unwrap();
        Config::save_theme(&path, Preference::AquaGraphite).unwrap();
        Config {
            jar: "/fixture/approved.jar".into(),
            groups: "42".into(),
            ..stale
        }
        .save_backend(&path)
        .unwrap();
        assert_eq!(Config::load(&path).unwrap().theme, Preference::AquaGraphite);

        Config::save_theme(&path, Preference::ObsidianGraphite).unwrap();
        let latest = Config::load(&path).unwrap();
        assert_eq!(latest.theme, Preference::ObsidianGraphite);
        assert!(latest.chatgpt);
        Config::save_chatgpt(&path, false).unwrap();
        assert!(!Config::load(&path).unwrap().chatgpt);
        assert_eq!(latest.jar, "/fixture/approved.jar");
        assert_eq!(latest.groups, "42");
    }

    #[test]
    fn setting_writes_leave_an_unreadable_profile_in_place() {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("desktop");
        private_directory(&profile).unwrap();
        let path = profile.join("settings.json");
        let missing = profile.join("missing.json");
        std::os::unix::fs::symlink(missing, &path).unwrap();

        assert!(Config::save_theme(&path, Preference::AquaGraphite).is_err());
        assert!(Config::default().save_backend(&path).is_err());
        assert!(path.symlink_metadata().unwrap().is_symlink());
    }

    #[test]
    fn settings_contention_times_out_without_replacing_the_profile() {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("desktop");
        let path = profile.join("settings.json");
        Config::save_theme(&path, Preference::AquaGraphite).unwrap();
        let lock = write_lock(&profile).unwrap();
        let result = Config::save_theme(&path, Preference::ObsidianGraphite);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(Config::load(&path).unwrap().theme, Preference::AquaGraphite);
        drop(lock);
        Config::save_theme(&path, Preference::ObsidianGraphite).unwrap();
    }

    #[test]
    fn rejects_embedded_proxy_credentials_and_unknown_fields() {
        for proxy in [
            "http://a:b@host:80",
            "socks5://host:0",
            "http://host:80/private",
            "socks5h://host",
        ] {
            assert!(
                Config {
                    proxy: proxy.into(),
                    ..Config::default()
                }
                .validate()
                .is_err()
            );
        }
        for proxy in ["http://host:80", "socks5h://[::1]:1080"] {
            assert!(
                Config {
                    proxy: proxy.into(),
                    ..Config::default()
                }
                .validate()
                .is_ok()
            );
        }
        assert!(serde_json::from_str::<Config>(r#"{"api_key":"synthetic"}"#).is_err());
    }
}
