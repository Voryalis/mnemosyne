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
    fn embedded_worker_scopes_backups_and_rechecks_manifest_bytes() {
        use crate::research::{Query, Reply};
        use serde_json::{Value, json};
        use std::{io::Write, process::Stdio};

        let root = tempfile::tempdir().unwrap();
        let state = root.path();
        fs::set_permissions(state, fs::Permissions::from_mode(0o700)).unwrap();
        let bundle = Bundle::prepare(state.to_str().unwrap().into()).unwrap();
        let run = |query: &Query| {
            let (operation, args) = query.call("group:42");
            let input = json!({
                "library": "/groups/42", "operation": operation, "state": state,
                "args": args, "allowWrite": false
            });
            let mut child = std::process::Command::new("python3")
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap())
                .arg("-IB")
                .arg(bundle.scripts.path().join("zotero_mcp.py"))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(input.to_string().as_bytes()).unwrap();
            drop(stdin);
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success());
            let data: Value = serde_json::from_slice(&output.stdout).unwrap();
            Reply::parse(query, data)
        };
        let list = Query::Backups { start: 0 };
        let Reply::Backups(empty) = run(&list).unwrap() else {
            panic!()
        };
        assert_eq!(empty.total, 0);
        let id = "a".repeat(32);
        for (name, library) in [(&id, "/groups/42"), (&"b".repeat(32), "/groups/43")] {
            let record = json!({
                "library": library, "kind": "notes", "created": 123, "summary": {"groups":[]}
            });
            let path = state.join("backups").join(format!("{name}.json"));
            fs::write(path, record.to_string()).unwrap();
        }
        let Reply::Backups(page) = run(&list).unwrap() else {
            panic!()
        };
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].backup_id, id);
        assert!(run(&Query::Inspect { id: id.clone() }).is_ok());
        assert!(run(&Query::Inspect { id: "b".repeat(32) }).is_err());

        let staged = state.join("evidence").join(&id);
        config::private_directory(&staged).unwrap();
        let manifest = json!([{
            "file":"file.txt", "title":"Test", "activity":"Review", "category":"compliance",
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        }]);
        fs::write(staged.join("manifest.json"), manifest.to_string()).unwrap();
        let file = staged.join("file.txt");
        fs::write(&file, "abc").unwrap();
        let preview = Query::Manifest {
            id,
            root: "ROOT0001".into(),
            preview: None,
        };
        assert!(matches!(run(&preview), Ok(Reply::Preview(_))));
        fs::write(file, "changed").unwrap();
        assert!(run(&preview).is_err());
    }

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
