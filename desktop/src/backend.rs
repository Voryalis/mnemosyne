use crate::config::{self, Config};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env,
    ffi::OsString,
    fs,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const RESPONSE_LIMIT: u64 = 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    Settings,
    JarMissing,
    JavaMissing,
    RoutesMissing,
    SessionOwned,
    SessionLock,
    Canceled,
    CredentialsUnavailable,
    StartupFailed,
    Timeout,
    Protocol,
    Exited,
    ZoteroDiscovery,
}

impl Problem {
    pub fn description(self) -> &'static str {
        match self {
            Self::Settings => "Check the configured backend path, library IDs, and proxy endpoint.",
            Self::JarMissing => "Build the Java backend or select its JAR in Settings.",
            Self::JavaMissing => "Install Java 21 and make java available on PATH.",
            Self::SessionOwned => "Another desktop instance owns a backend session.",
            Self::SessionLock => {
                "Check that the desktop configuration directory is writable and private."
            }
            Self::Canceled => "The pending connection operation was canceled.",
            Self::RoutesMissing => "Configure a personal library or Zotero group in Settings.",
            Self::CredentialsUnavailable => {
                "Automatic discovery needs a Zotero key. Unlock Secret Service or supply ZOTERO_API_KEY."
            }
            Self::StartupFailed => {
                "The Java backend failed to start. Verify Java 21 and the selected JAR."
            }
            Self::Timeout => {
                "The local MCP request timed out. Check the configured proxy and Zotero connection."
            }
            Self::Protocol => "The backend returned an invalid or unsupported MCP response.",
            Self::Exited => "The owned Java process has exited. Start it again from Connections.",
            Self::ZoteroDiscovery => {
                "Zotero discovery is unavailable. Check the key, library grants and network or proxy."
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Library {
    pub alias: String,
    pub name: String,
    pub read: bool,
    pub write: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Discovery {
    pub discovery_status: String,
    pub library_details: Vec<Library>,
}

pub struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    next_id: u64,
    pub version: String,
    session_lock: Option<fs::File>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MCP client")
    }
}

fn env_value(key: &str, setting: String) -> String {
    if setting.is_empty() {
        env::var(key).unwrap_or_default()
    } else {
        setting
    }
}

pub fn jar_path(config: &Config) -> Option<PathBuf> {
    let path = PathBuf::from(env_value("MNEMOSYNE_BACKEND_JAR", config.jar.clone()));
    if path.as_os_str().is_empty() {
        let path = env::current_dir().ok()?.join("target/mnemosyne.jar");
        return path.is_file().then_some(path);
    }
    (path.is_absolute() && path.is_file()).then_some(path)
}

enum CredentialSource {
    Environment(OsString),
    SecretService,
}

async fn credential(source: CredentialSource) -> Option<OsString> {
    match source {
        CredentialSource::Environment(value) => return Some(value),
        CredentialSource::SecretService => {}
    }
    let mut child = Command::new("secret-tool")
        .args([
            "lookup",
            "application",
            "mnemosyne-desktop",
            "credential",
            "zotero",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let output = child.stdout.take()?;
    let secret = timeout(Duration::from_secs(3), async {
        let mut bytes = Vec::new();
        output.take(4097).read_to_end(&mut bytes).await.ok()?;
        if bytes.len() > 4096 || !child.wait().await.ok()?.success() {
            return None;
        }
        String::from_utf8(bytes).ok()
    })
    .await
    .ok()??;
    let secret = secret.trim_end_matches(['\r', '\n']);
    (!secret.is_empty() && !secret.contains(['\r', '\n', '\0'])).then(|| secret.into())
}

pub async fn start(config: Config, settings_path: Option<PathBuf>) -> Result<Client, Problem> {
    let mut config = Config {
        user: env_value("ZOTERO_USER_ID", config.user),
        groups: env_value("ZOTERO_GROUP_IDS", config.groups),
        proxy: env_value("MNEMOSYNE_PROXY", config.proxy),
        ..config
    };
    config.groups = config
        .groups
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(",");
    config.user = config.user.trim().to_owned();
    config.validate().map_err(|_| Problem::Settings)?;
    let jar = jar_path(&config).ok_or(Problem::JarMissing)?;
    if config.user.is_empty() && config.groups.is_empty() {
        return Err(Problem::RoutesMissing);
    }
    let path = settings_path.ok_or(Problem::SessionLock)?;
    let lock = tokio::task::spawn_blocking(move || session_lock(&path))
        .await
        .map_err(|_| Problem::SessionLock)??;
    let configured_key = env::var_os("ZOTERO_API_KEY").filter(|value| !value.is_empty());
    let key = if let Some(value) = configured_key {
        credential(CredentialSource::Environment(value)).await
    } else {
        credential(CredentialSource::SecretService).await
    };
    if (config.user == "auto" || config.groups == "auto") && key.is_none() {
        return Err(Problem::CredentialsUnavailable);
    }
    let mut command = Command::new("java");
    command
        .arg("-jar")
        .arg(jar)
        .arg("stdio")
        .env("ZOTERO_USER_ID", config.user)
        .env("ZOTERO_GROUP_IDS", config.groups)
        .env("MNEMOSYNE_PROXY", config.proxy)
        .env("MNEMOSYNE_ACCESS_MODE", "read-only")
        .env_remove("MNEMOSYNE_WRITE_LIBRARIES")
        .env_remove("MNEMOSYNE_MAINTENANCE_DIR")
        .env_remove("MNEMOSYNE_MAINTENANCE_SCRIPT")
        .env_remove("MNEMOSYNE_HTTP_TOKEN")
        .env_remove("MNEMOSYNE_PORT")
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .env_remove("_JAVA_OPTIONS")
        .env_remove("ZOTERO_API_KEY");
    if let Some(key) = key {
        command.env("ZOTERO_API_KEY", key);
    }
    let mut client = Client::launch(command, REQUEST_TIMEOUT).await?;
    client.session_lock = Some(lock);
    Ok(client)
}

fn session_lock(settings_path: &Path) -> Result<fs::File, Problem> {
    let directory = settings_path.parent().ok_or(Problem::SessionLock)?;
    config::private_directory(directory).map_err(|_| Problem::SessionLock)?;
    let lock = directory.join("session.lock");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&lock)
        .map_err(|_| Problem::SessionLock)?;
    config::check_private(&lock, false).map_err(|_| Problem::SessionLock)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(Problem::SessionOwned),
        Err(fs::TryLockError::Error(_)) => Err(Problem::SessionLock),
    }
}

impl Client {
    async fn launch(mut command: Command, deadline: Duration) -> Result<Self, Problem> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    Problem::JavaMissing
                } else {
                    Problem::StartupFailed
                }
            })?;
        let input = child.stdin.take().ok_or(Problem::StartupFailed)?;
        let output = BufReader::new(child.stdout.take().ok_or(Problem::StartupFailed)?);
        let mut client = Self {
            child,
            input: Some(input),
            output,
            next_id: 0,
            version: String::new(),
            session_lock: None,
        };
        let result = timeout(deadline, async {
            let reply = client.request("initialize", json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "mnemosyne-desktop", "version": env!("CARGO_PKG_VERSION")}
            })).await?;
            if !matches!(
                reply["protocolVersion"].as_str(),
                Some("2025-03-26" | "2025-06-18" | "2025-11-25")
            ) || reply["serverInfo"]["name"] != "MNEMOSYNE"
                || !reply["capabilities"]["tools"].is_object()
            {
                return Err(Problem::Protocol);
            }
            let version = reply["serverInfo"]["version"]
                .as_str()
                .filter(|value| {
                    !value.is_empty()
                        && value.len() <= 48
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || b".-".contains(&byte))
                })
                .ok_or(Problem::Protocol)?;
            client.version = version.to_owned();
            client
                .send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
                .await
        })
        .await
        .map_err(|_| Problem::Timeout)?;
        result?;
        Ok(client)
    }

    async fn send(&mut self, frame: Value) -> Result<(), Problem> {
        let input = self.input.as_mut().ok_or(Problem::Exited)?;
        let mut bytes = serde_json::to_vec(&frame).map_err(|_| Problem::Protocol)?;
        bytes.push(b'\n');
        input.write_all(&bytes).await.map_err(|_| Problem::Exited)
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, Problem> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        for _ in 0..16 {
            let mut bytes = Vec::new();
            let count = (&mut self.output)
                .take(RESPONSE_LIMIT)
                .read_until(b'\n', &mut bytes)
                .await
                .map_err(|_| Problem::Protocol)?;
            if count == 0 {
                return Err(Problem::Exited);
            }
            if bytes.last() != Some(&b'\n') {
                return Err(Problem::Protocol);
            }
            let frame: Value = serde_json::from_slice(&bytes).map_err(|_| Problem::Protocol)?;
            if frame["jsonrpc"] != "2.0" {
                return Err(Problem::Protocol);
            }
            if frame["id"] == id {
                return frame.get("result").cloned().ok_or(Problem::Protocol);
            }
        }
        Err(Problem::Protocol)
    }

    pub async fn discover(&mut self) -> Result<Discovery, Problem> {
        let value = timeout(
            REQUEST_TIMEOUT,
            self.request(
                "tools/call",
                json!({
                    "name": "refresh_libraries", "arguments": {}
                }),
            ),
        )
        .await
        .map_err(|_| Problem::Timeout)??;
        if value["isError"] == true {
            return Err(Problem::ZoteroDiscovery);
        }
        let result = if let Some(data) = value.get("structuredContent") {
            serde_json::from_value(data.clone())
        } else {
            serde_json::from_str(
                value["content"][0]["text"]
                    .as_str()
                    .ok_or(Problem::Protocol)?,
            )
        }
        .map_err(|_| Problem::Protocol)?;
        Ok(result)
    }

    pub fn exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    pub async fn stop(mut self) {
        drop(self.input.take());
        if !matches!(
            timeout(Duration::from_secs(2), self.child.wait()).await,
            Ok(Ok(_))
        ) {
            let _ = timeout(Duration::from_secs(2), self.child.kill()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn one_owned_session_per_profile() {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("mnemosyne/settings.json");
        let first = session_lock(&profile).unwrap();
        assert_eq!(session_lock(&profile).unwrap_err(), Problem::SessionOwned);
        drop(first);
        assert!(session_lock(&profile).is_ok());
    }

    #[tokio::test]
    async fn released_backend_negotiates_mcp_when_jar_is_supplied() {
        let Some(jar) = env::var_os("MNEMOSYNE_TEST_BACKEND_JAR") else {
            return;
        };
        let mut command = Command::new("java");
        command
            .env_clear()
            .env("PATH", env::var_os("PATH").unwrap_or_default())
            .env("ZOTERO_GROUP_IDS", "42")
            .env("MNEMOSYNE_PROXY", "http://127.0.0.1:1")
            .arg("-jar")
            .arg(jar)
            .arg("stdio");
        let client = Client::launch(command, REQUEST_TIMEOUT).await.unwrap();
        assert_eq!(client.version, "0.1.0");
        client.stop().await;
    }

    #[tokio::test]
    async fn reports_missing_executable_early() {
        assert_eq!(
            Client::launch(Command::new("/nonexistent/mnemosyne-java"), REQUEST_TIMEOUT)
                .await
                .unwrap_err(),
            Problem::JavaMissing
        );
    }

    #[tokio::test]
    async fn checks_backend_version_and_stops_owned_process() {
        let fixture = r#"read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"MNEMOSYNE","version":"0.1.0"}}}'
read -r line
read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"structuredContent":{"libraryDetails":[],"discoveryStatus":"ok"}}}'
while read -r line; do :; done"#;
        let mut client = Client::launch(command(fixture), REQUEST_TIMEOUT)
            .await
            .unwrap();
        assert_eq!(client.version, "0.1.0");
        assert_eq!(client.discover().await.unwrap().discovery_status, "ok");
        assert!(!client.exited());
        client.stop().await;
    }

    #[tokio::test]
    async fn startup_timeout_and_malformed_frames_are_bounded() {
        assert_eq!(
            Client::launch(
                command("read -r line; read -r line"),
                Duration::from_millis(50)
            )
            .await
            .unwrap_err(),
            Problem::Timeout
        );
        assert_eq!(
            Client::launch(
                command("read -r line; printf 'synthetic-secret\\n'"),
                REQUEST_TIMEOUT
            )
            .await
            .unwrap_err(),
            Problem::Protocol
        );
        assert_eq!(
            Client::launch(command("read -r line; exit 1"), REQUEST_TIMEOUT)
                .await
                .unwrap_err(),
            Problem::Exited
        );
        let diagnostic = serde_json::to_string(&Problem::Protocol).unwrap();
        assert_eq!(diagnostic, "\"protocol\"");
        assert!(!diagnostic.contains("synthetic-secret"));
    }
}
