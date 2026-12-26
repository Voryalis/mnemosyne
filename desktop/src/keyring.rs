use std::{env, process::Stdio, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

const ZOTERO: &str = "zotero";
const TUNNEL: &str = "tunnel-mnemosyne";
pub const ZOTERO_KEYS: &str = "https://www.zotero.org/settings/keys";

#[derive(Clone, Copy)]
pub enum Change {
    Store,
    Remove,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    Failed,
    TimedOut,
}

impl Error {
    pub fn description(&self) -> &'static str {
        match self {
            Self::Unavailable => {
                "Linux Secret Service is unavailable. Install libsecret and start a session keyring."
            }
            Self::Failed => {
                "The keyring operation did not complete. Unlock Secret Service and check whether the application entry exists."
            }
            Self::TimedOut => "The keyring operation timed out. Unlock Secret Service and retry.",
        }
    }
}

pub fn valid_key(value: &str) -> bool {
    (1..=256).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn command(operation: &str, credential: &str) -> Command {
    let mut cmd = Command::new("/usr/bin/secret-tool");
    cmd.env_clear().arg(operation);
    for variable in ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "HOME"] {
        if let Some(value) = env::var_os(variable) {
            cmd.env(variable, value);
        }
    }
    if operation == "store" {
        cmd.arg(if credential == TUNNEL {
            "--label=MNEMOSYNE tunnel runtime key"
        } else {
            "--label=MNEMOSYNE Zotero key"
        });
    }
    cmd.args(["application", "mnemosyne-desktop", "credential", credential]);
    cmd
}

async fn run(mut cmd: Command, secret: Option<String>) -> Result<String, Error> {
    let mut child = cmd
        .stdin(if secret.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| Error::Unavailable)?;
    timeout(Duration::from_secs(5), async {
        if let Some(secret) = secret {
            let mut input = child.stdin.take().ok_or(Error::Failed)?;
            input
                .write_all(secret.as_bytes())
                .await
                .map_err(|_| Error::Failed)?;
        }
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .ok_or(Error::Failed)?
            .take(4097)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| Error::Failed)?;
        if bytes.len() > 4096 || !child.wait().await.map_err(|_| Error::Failed)?.success() {
            return Err(Error::Failed);
        }
        String::from_utf8(bytes).map_err(|_| Error::Failed)
    })
    .await
    .map_err(|_| Error::TimedOut)?
}

pub async fn change(action: Change, secret: String) -> Result<(), Error> {
    match action {
        Change::Store if valid_key(&secret) => run(command("store", ZOTERO), Some(secret))
            .await
            .map(|_| ()),
        Change::Remove => run(command("clear", ZOTERO), None).await.map(|_| ()),
        Change::Store => Err(Error::Failed),
    }
}

pub async fn lookup() -> Option<std::ffi::OsString> {
    let output = run(command("lookup", ZOTERO), None).await.ok()?;
    let key = output.trim_end_matches(['\r', '\n']);
    valid_key(key).then(|| key.into())
}

pub async fn store_runtime_key(key: String) -> Result<(), Error> {
    run(command("store", TUNNEL), Some(key)).await.map(|_| ())
}

pub async fn runtime_key() -> Option<String> {
    let output = run(command("lookup", TUNNEL), None).await.ok()?;
    let key = output.trim_end_matches(['\r', '\n']);
    (!key.is_empty()).then(|| key.to_owned())
}

pub async fn forget_runtime_key() -> Result<(), Error> {
    run(command("clear", TUNNEL), None).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mocked_keyring_receives_key_on_stdin_and_redacts_failure() {
        let mut accepted = Command::new("/bin/sh");
        accepted.args(["-c", "test \"$(cat)\" = Fixture123 && test \"$#\" = 0"]);
        assert!(run(accepted, Some("Fixture123".into())).await.is_ok());
        let mut rejected = Command::new("/bin/sh");
        rejected.args(["-c", "cat >&2; exit 1"]);
        assert_eq!(
            run(rejected, Some("Fixture123".into())).await,
            Err(Error::Failed)
        );
        assert_eq!(
            run(Command::new("/missing-fixture"), None).await,
            Err(Error::Unavailable)
        );
    }

    // Only run inside a disposable D-Bus session and keyring.
    #[tokio::test]
    #[ignore = "requires an isolated Secret Service session"]
    async fn isolated_secret_service_roundtrip() {
        assert_eq!(
            env::var("MNEMOSYNE_ISOLATED_KEYRING_TEST").as_deref(),
            Ok("1"),
            "use the dedicated isolated CI fixture"
        );
        assert!(lookup().await.is_none());
        assert!(
            change(Change::Store, "FixtureFirst123".into())
                .await
                .is_ok()
        );
        store_runtime_key("fixture-runtime_01".into())
            .await
            .unwrap();
        assert_eq!(runtime_key().await.as_deref(), Some("fixture-runtime_01"));
        forget_runtime_key().await.unwrap();
        assert!(runtime_key().await.is_none());
        let first = std::ffi::OsStr::new("FixtureFirst123");
        assert_eq!(lookup().await.as_deref(), Some(first));
        assert!(
            change(Change::Store, "FixtureSecond456".into())
                .await
                .is_ok()
        );
        let second = std::ffi::OsStr::new("FixtureSecond456");
        assert_eq!(lookup().await.as_deref(), Some(second));
        assert_eq!(change(Change::Remove, String::new()).await, Ok(()));
        assert!(lookup().await.is_none());
    }

    #[test]
    fn validates_zotero_key_input() {
        assert!(valid_key("Fixture123"));
        assert!(!valid_key("Fixture\n123"));
        assert!(!valid_key(&"a".repeat(257)));
    }
}
