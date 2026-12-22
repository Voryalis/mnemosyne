use crate::config;
use std::{fs, io, os::unix::fs::PermissionsExt, path::Path};
use tempfile::TempDir;
use tokio::process::Command;

const MODULES: [(&str, &[u8]); 4] = [
    (
        "zotero_mcp.py",
        include_bytes!("../../../scripts/zotero_mcp.py"),
    ),
    (
        "zotero_maintenance.py",
        include_bytes!("../../../scripts/zotero_maintenance.py"),
    ),
    (
        "zotero_ai_evidence.py",
        include_bytes!("../../../scripts/zotero_ai_evidence.py"),
    ),
    (
        "zotero_transport.py",
        include_bytes!("../../../scripts/zotero_transport.py"),
    ),
];

// The script path is always generated from this build. Never execute files
// found in a user-selected state directory or inherited from the environment.
pub struct Bundle {
    scripts: TempDir,
    pub directory: String,
}

impl Bundle {
    pub fn prepare(directory: String) -> io::Result<Self> {
        let path = Path::new(&directory);
        if !path.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        config::check_private(path, true)?;
        let scripts = tempfile::Builder::new().prefix("mnemosyne-").tempdir()?;
        fs::set_permissions(scripts.path(), fs::Permissions::from_mode(0o700))?;
        config::check_private(scripts.path(), true)?;
        for (name, bytes) in MODULES {
            fs::write(scripts.path().join(name), bytes)?;
        }
        Ok(Self { scripts, directory })
    }

    pub fn configure(&self, command: &mut Command) {
        command
            .env("MNEMOSYNE_MAINTENANCE_DIR", &self.directory)
            .env(
                "MNEMOSYNE_MAINTENANCE_SCRIPT",
                self.scripts.path().join("zotero_mcp.py"),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn refuses_missing_shared_and_symlinked_state() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        let alias = root.path().join("alias");
        let prepare = |path: &Path| Bundle::prepare(path.to_str().unwrap().into());
        assert!(prepare(&state).is_err());
        assert!(!state.exists());
        fs::create_dir(&state).unwrap();
        fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(prepare(&state).is_err());
        fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
        symlink(&state, &alias).unwrap();
        assert!(prepare(&alias).is_err());
        let bundle = prepare(&state).unwrap();
        let dir = bundle.scripts.path().to_owned();
        assert!(!dir.starts_with(&state));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        drop(bundle);
        assert!(!dir.exists());
    }
}
