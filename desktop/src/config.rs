use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    io::Read,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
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
    pub fn load(path: &Path) -> io::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        check_private(path.parent().ok_or(io::ErrorKind::InvalidInput)?, true)?;
        check_private(path, false)?;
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

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        self.validate().map_err(|_| io::ErrorKind::InvalidData)?;
        private_directory(parent)?;
        if path.exists() {
            check_private(path, false)?;
        }
        let file = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(file.as_file(), self)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        fs::File::open(parent)?.sync_all()
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if [&self.jar, &self.user, &self.groups, &self.proxy]
            .into_iter()
            .any(|value| value.len() > 2048 || value.chars().any(char::is_control))
        {
            return Err("Settings must be single-line values of at most 2048 bytes.");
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
    fn defaults_to_nivoryth_and_persists_every_preference() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("desktop/config.json");
        assert_eq!(Config::load(&path).unwrap().theme, Preference::Nivoryth);
        for theme in Preference::ALL {
            Config {
                theme,
                ..Config::default()
            }
            .save(&path)
            .unwrap();
            assert_eq!(Config::load(&path).unwrap().theme, theme);
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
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
