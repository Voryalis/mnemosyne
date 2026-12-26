mod worker;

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
    ReadTool,
    AttachmentRead,
    Maintenance,
}

impl Problem {
    pub fn description(self) -> &'static str {
        match self {
            Self::Settings => "Check the configured backend path, library IDs, and proxy endpoint.",
            Self::JarMissing => "Review the backend JAR in Setup and save its path in Settings.",
            Self::JavaMissing => "Install Java 21 and make java available on PATH.",
            Self::SessionOwned => "Another desktop instance owns a backend session.",
            Self::SessionLock => {
                "Check that the desktop configuration directory is writable and private."
            }
            Self::Canceled => "The pending backend operation was canceled.",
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
            Self::Maintenance => {
                "Maintenance failed. Check Python 3.10+, the private folder, library access and selected records. For SOCKS, check PySocks."
            }
            Self::AttachmentRead => {
                "Could not read the attachment. Check that the file is synced, accessible and no larger than 25 MiB."
            }
            Self::ReadTool => {
                "The backend could not complete the read. Check library permissions and try again."
            }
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
    _session_lock: Option<fs::File>,
    pub worker: Option<worker::Bundle>,
    pub access: Access,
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

fn library_routes(config: &Config) -> (String, String) {
    let user = env_value("ZOTERO_USER_ID", config.user.clone());
    let groups = env_value("ZOTERO_GROUP_IDS", config.groups.clone());
    (user, groups)
}

pub fn library_routes_configured(config: &Config) -> bool {
    let (user, groups) = library_routes(config);
    !user.trim().is_empty() || !groups.trim().is_empty()
}

pub fn jar_path(config: &Config) -> Option<PathBuf> {
    let path = PathBuf::from(env_value("MNEMOSYNE_BACKEND_JAR", config.jar.clone()));
    (path.is_absolute() && path.is_file()).then_some(path)
}

// The Linux archive keeps the executable under target/release and the JAR in target.
// Discovery can suggest this path even when another directory launched the desktop.
pub fn bundled_jar(executable: &Path) -> Option<PathBuf> {
    let directory = executable.parent()?;
    let adjacent = directory.join("mnemosyne.jar");
    if adjacent.is_file() {
        return Some(adjacent);
    }
    let target = directory.parent()?;
    if directory.ends_with("release") && target.ends_with("target") {
        let jar = target.join("mnemosyne.jar");
        return jar.is_file().then_some(jar);
    }
    None
}

pub fn jar_candidates(config: &Config) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for path in [
        jar_path(config),
        env::var_os("MNEMOSYNE_BACKEND_JAR").map(PathBuf::from),
        env::current_exe().ok().and_then(|exe| bundled_jar(&exe)),
        env::current_dir()
            .ok()
            .map(|dir| dir.join("target/mnemosyne.jar")),
        Some(PathBuf::from("/usr/share/mnemosyne/mnemosyne.jar")),
        Some(PathBuf::from("/opt/mnemosyne/mnemosyne.jar")),
    ]
    .into_iter()
    .flatten()
    {
        if path.is_absolute() && path.is_file() && !candidates.contains(&path) {
            candidates.push(path);
        }
    }
    candidates
}

pub async fn start(
    config: Config,
    settings_path: Option<PathBuf>,
    mut cancel: tokio::sync::oneshot::Receiver<()>,
) -> Result<Client, Problem> {
    let (user, groups) = library_routes(&config);
    let mut config = Config {
        user,
        groups,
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
    if config.user.is_empty() && config.groups.is_empty() {
        return Err(Problem::RoutesMissing);
    }
    let jar = jar_path(&config).ok_or(Problem::JarMissing)?;
    let path = settings_path.ok_or(Problem::SessionLock)?;
    let lock = tokio::task::spawn_blocking(move || session_lock(&path))
        .await
        .map_err(|_| Problem::SessionLock)??;
    let configured_key = env::var_os("ZOTERO_API_KEY").filter(|value| !value.is_empty());
    let key = if let Some(value) = configured_key {
        Some(value)
    } else {
        tokio::select! {
            biased;
            _ = &mut cancel => return Err(Problem::Canceled),
            key = crate::keyring::lookup() => key,
        }
    };
    if (config.user == "auto" || config.groups == "auto") && key.is_none() {
        return Err(Problem::CredentialsUnavailable);
    }
    let directory = config.maintenance_dir.clone();
    let access = Access { config, key };
    let mut command = access.java(&jar);
    // A missing private directory must not prevent ordinary library reads.
    let worker = if directory.is_empty() {
        None
    } else {
        tokio::task::spawn_blocking(move || worker::Bundle::prepare(directory))
            .await
            .ok()
            .and_then(Result::ok)
    };
    if let Some(bundle) = &worker {
        bundle.configure(&mut command);
    }
    let mut client = Client::launch_cancellable(command, REQUEST_TIMEOUT, Some(lock), async {
        let _ = cancel.await;
    })
    .await?;
    client.worker = worker;
    client.access = access;
    Ok(client)
}

// Keep the verified session's exact routes and credential for its optional tunnel.
// Never derive them from pending settings edits or a later keyring lookup.
#[derive(Clone, Default)]
pub struct Access {
    pub config: Config,
    pub key: Option<OsString>,
}

impl Access {
    pub fn configure(&self, command: &mut Command) {
        command
            .env_clear()
            .env("ZOTERO_USER_ID", &self.config.user)
            .env("ZOTERO_GROUP_IDS", &self.config.groups)
            .env("MNEMOSYNE_PROXY", &self.config.proxy)
            .env("MNEMOSYNE_ACCESS_MODE", "read-only");
        for variable in ["PATH", "HOME", "LANG", "LC_ALL", "LC_CTYPE", "TMPDIR"] {
            if let Some(value) = env::var_os(variable) {
                command.env(variable, value);
            }
        }
        if let Some(key) = &self.key {
            command.env("ZOTERO_API_KEY", key);
        }
    }

    fn java(&self, jar: &Path) -> Command {
        let mut command = Command::new("java");
        self.configure(&mut command);
        command.arg("-jar").arg(jar).arg("stdio");
        command
    }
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
    #[cfg(test)]
    async fn launch(command: Command, deadline: Duration) -> Result<Self, Problem> {
        Self::launch_cancellable(command, deadline, None, std::future::pending()).await
    }

    async fn launch_cancellable(
        mut command: Command,
        deadline: Duration,
        session_lock: Option<fs::File>,
        cancel: impl Future<Output = ()>,
    ) -> Result<Self, Problem> {
        tokio::pin!(cancel);
        tokio::select! {
            biased;
            _ = &mut cancel => return Err(Problem::Canceled),
            () = std::future::ready(()) => {}
        }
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
            _session_lock: session_lock,
            worker: None,
            access: Access::default(),
        };
        let handshake = async {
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
        };
        let result = tokio::select! {
            biased;
            _ = &mut cancel => Err(Problem::Canceled),
            handshake = timeout(deadline, handshake) => handshake.unwrap_or(Err(Problem::Timeout)),
        };
        if let Err(problem) = result {
            client.stop().await;
            return Err(problem);
        }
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
                return match (frame.get("result"), frame.get("error")) {
                    (Some(result), None) => Ok(result.clone()),
                    (None, Some(error))
                        if method == "tools/call"
                            && error["code"].as_i64().is_some()
                            && error["message"].is_string() =>
                    {
                        Err(Problem::ReadTool)
                    }
                    _ => Err(Problem::Protocol),
                };
            }
        }
        Err(Problem::Protocol)
    }

    async fn tool_data(&mut self, name: &str, arguments: Value) -> Result<Value, Problem> {
        let deadline = match name {
            "verify_evidence_archive"
            | "plan_evidence_archive"
            | "list_backups"
            | "inspect_backup" => Duration::from_secs(155),
            _ => REQUEST_TIMEOUT,
        };
        let value = timeout(
            deadline,
            self.request("tools/call", json!({"name": name, "arguments": arguments})),
        )
        .await
        .map_err(|_| Problem::Timeout)??;
        if value["isError"] == true {
            return Err(Problem::ReadTool);
        }
        if let Some(data) = value
            .get("structuredContent")
            .filter(|data| !data.is_null())
        {
            return Ok(data.clone());
        }
        serde_json::from_str(
            value["content"][0]["text"]
                .as_str()
                .ok_or(Problem::Protocol)?,
        )
        .map_err(|_| Problem::Protocol)
    }

    pub async fn discover(&mut self) -> Result<Discovery, Problem> {
        let data = self
            .tool_data("refresh_libraries", json!({}))
            .await
            .map_err(|error| {
                if error == Problem::ReadTool {
                    Problem::ZoteroDiscovery
                } else {
                    error
                }
            })?;
        serde_json::from_value(data).map_err(|_| Problem::Protocol)
    }

    pub async fn read(
        &mut self,
        library: &str,
        query: &crate::research::Query,
    ) -> Result<crate::research::Reply, Problem> {
        if query.needs_worker() && (self.worker.is_none() || !query.valid_worker_request()) {
            return Err(Problem::Maintenance);
        }
        let (name, arguments) = query.call(library);
        let data = match self.tool_data(name, arguments).await {
            Err(Problem::ReadTool) if query.needs_worker() => return Err(Problem::Maintenance),
            result => result?,
        };
        crate::research::Reply::parse(query, data).map_err(|_| Problem::Protocol)
    }

    pub async fn read_cancellable(
        mut self,
        library: &str,
        query: &crate::research::Query,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> (Option<Self>, Result<crate::research::Reply, Problem>) {
        let result = tokio::select! {
            biased;
            _ = cancel => Err(Problem::Canceled),
            reply = self.read(library, query) => reply,
        };
        self.finish_request(result).await
    }

    pub async fn discover_cancellable(
        mut self,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> (Option<Self>, Result<Discovery, Problem>) {
        let result = tokio::select! {
            biased;
            _ = cancel => Err(Problem::Canceled),
            reply = self.discover() => reply,
        };
        self.finish_request(result).await
    }

    async fn finish_request<T>(
        mut self,
        result: Result<T, Problem>,
    ) -> (Option<Self>, Result<T, Problem>) {
        // Cancellation, malformed frames and timeouts leave the stream unsafe to reuse.
        if matches!(
            result,
            Err(Problem::Canceled | Problem::Timeout | Problem::Protocol | Problem::Exited)
        ) || self.exited()
        {
            self.stop().await;
            (None, result.and(Err(Problem::Exited)))
        } else {
            (Some(self), result)
        }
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
    async fn released_backend_exposes_read_only_desktop_contract() {
        let Some(jar) = env::var_os("MNEMOSYNE_TEST_BACKEND_JAR") else {
            return;
        };
        let command = Access {
            config: Config {
                groups: "42".to_owned(),
                proxy: "http://127.0.0.1:1".to_owned(),
                ..Config::default()
            },
            key: None,
        }
        .java(Path::new(&jar));
        let mut client = Client::launch(command, REQUEST_TIMEOUT).await.unwrap();
        assert_eq!(client.version, "0.1.0");
        let listing = client.request("tools/list", json!({})).await.unwrap();
        let tools = listing["tools"].as_array().unwrap();
        use crate::research::{ChildKind, Query};
        let key = "FIXTURE1";
        let queries = [
            Query::Collections { start: 0 },
            Query::References {
                collection: Some(key.into()),
                start: 0,
            },
            Query::Search {
                query: "fixture".into(),
                start: 0,
            },
            Query::Detail { key: key.into() },
            Query::Children {
                key: key.into(),
                kind: ChildKind::Attachments,
                start: 0,
            },
            Query::Children {
                key: key.into(),
                kind: ChildKind::Notes,
                start: 0,
            },
            Query::Note {
                key: key.into(),
                offset: 0,
            },
            Query::Attachment {
                key: "ATTACH01".into(),
                parent: key.into(),
                page: 1,
                offset: 0,
            },
            Query::BibTeX { key: key.into() },
            Query::Standalone { start: 0 },
            Query::Verify {
                key: key.into(),
                expected: "a".repeat(64),
            },
            Query::Backups { start: 0 },
            Query::Inspect { id: "a".repeat(32) },
            Query::Manifest {
                id: "b".repeat(32),
                root: key.into(),
                preview: None,
            },
            Query::Manifest {
                id: "b".repeat(32),
                root: key.into(),
                preview: Some(Box::new(crate::research::archive::Expected {
                    plan: "a".repeat(64),
                    files: vec!["b".repeat(64)],
                })),
            },
            Query::Duplicates,
        ];
        for (name, args) in queries
            .into_iter()
            .map(|query| query.call("group:42"))
            .chain(std::iter::once(("refresh_libraries", json!({}))))
        {
            let tool = tools
                .iter()
                .find(|tool| tool["name"] == name)
                .unwrap_or_else(|| panic!("The released JAR did not advertise {name}"));
            assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
            assert_eq!(tool["annotations"]["destructiveHint"], false, "{name}");
            let schema = &tool["inputSchema"];
            for key in schema["required"].as_array().unwrap() {
                let key = key.as_str().unwrap();
                assert!(args.get(key).is_some(), "{name} missing required {key}");
            }
            for (key, value) in args.as_object().unwrap() {
                let kind = if value.is_string() {
                    "string"
                } else {
                    "integer"
                };
                assert_eq!(schema["properties"][key]["type"], kind, "{name}.{key}");
            }
        }
        let discovery = client.discover().await.unwrap();
        assert_eq!(discovery.discovery_status, "unavailable");
        assert_eq!(discovery.library_details.len(), 1);
        assert_eq!(discovery.library_details[0].alias, "group:42");
        assert!(!discovery.library_details[0].read);
        assert!(!discovery.library_details[0].write);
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
    async fn discovery_keeps_a_healthy_session_and_stops_on_cancellation() {
        let fixture = r#"read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"MNEMOSYNE","version":"0.1.0"}}}'
read -r line
read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"structuredContent":{"libraryDetails":[],"discoveryStatus":"ok"}}}'
while read -r line; do :; done"#;
        let client = Client::launch(command(fixture), REQUEST_TIMEOUT)
            .await
            .unwrap();
        assert_eq!(client.version, "0.1.0");
        let (_cancel, receiver) = tokio::sync::oneshot::channel();
        let (client, discovery) = client.discover_cancellable(receiver).await;
        assert_eq!(discovery.unwrap().discovery_status, "ok");
        let mut client = client.expect("successful discovery keeps the session open");
        assert!(!client.exited());
        let (cancel, receiver) = tokio::sync::oneshot::channel();
        cancel.send(()).unwrap();
        let (client, result) = client.discover_cancellable(receiver).await;
        assert!(client.is_none());
        assert!(matches!(result, Err(Problem::Canceled)));
    }

    #[tokio::test]
    async fn read_discards_stale_ids_and_redacts_rejected_tool_data() {
        use crate::research::{Query, Reply};
        let fixture = r#"read -r line
printf '%s
' '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"MNEMOSYNE","version":"0.1.0"}}}'
read -r line
read -r line
case "$line" in *list_collections*) ;; *) exit 1;; esac
printf '%s
' '{"jsonrpc":"2.0","id":0,"result":{"structuredContent":{"items":[{"invalid":true}]}}}'
printf '%s
' '{"jsonrpc":"2.0","id":1,"result":{"structuredContent":{"items":[],"nextStart":null}}}'
read -r line
printf '%s
' '{"jsonrpc":"2.0","id":2,"result":{"isError":true,"content":[{"text":"synthetic-private-detail"}]}}'
read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":3,"error":{"code":-32602,"message":"synthetic-private-detail"}}'
read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":4,"result":{"structuredContent":{"items":[],"nextStart":null}}}'
while read -r line; do :; done"#;
        let mut client = Client::launch(command(fixture), REQUEST_TIMEOUT)
            .await
            .unwrap();
        let query = Query::Collections { start: 0 };
        assert!(
            matches!(client.read("group:42", &query).await, Ok(Reply::Collections(page)) if page.items.is_empty())
        );
        assert!(matches!(
            client.read("group:42", &query).await,
            Err(Problem::ReadTool)
        ));
        let (_cancel, receiver) = tokio::sync::oneshot::channel();
        let (session, result) = client.read_cancellable("group:42", &query, receiver).await;
        assert!(matches!(result, Err(Problem::ReadTool)));
        let mut client = session.expect("a framed tool error keeps the session open");
        assert!(matches!(
            client.read("group:42", &query).await,
            Ok(Reply::Collections(_))
        ));
        let (cancel, receiver) = tokio::sync::oneshot::channel();
        cancel.send(()).unwrap();
        let (session, result) = client.read_cancellable("group:42", &query, receiver).await;
        assert!(session.is_none());
        assert!(matches!(result, Err(Problem::Canceled)));
    }

    #[tokio::test]
    async fn null_structured_content_falls_back_to_java_text() {
        let fixture = r#"read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"MNEMOSYNE","version":"0.1.0"}}}'
read -r line
read -r line
printf '%s\n' "$FIXTURE_RESULT"
while read -r line; do :; done"#;
        let mut command = command(fixture);
        command.env(
            "FIXTURE_RESULT",
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": {
                    "structuredContent": null,
                    "content": [{"type": "text", "text": json!({
                        "discoveryStatus": "ok",
                        "libraryDetails": [],
                    }).to_string()}],
                },
            })
            .to_string(),
        );
        let mut client = Client::launch(command, REQUEST_TIMEOUT).await.unwrap();
        assert_eq!(client.discover().await.unwrap().discovery_status, "ok");
        client.stop().await;
    }

    #[tokio::test]
    async fn partial_read_on_connection_loss_discards_session() {
        let fixture = r#"read -r line
printf '%s
' '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"MNEMOSYNE","version":"0.1.0"}}}'
read -r line
read -r line
printf '%s' '{"jsonrpc":"2.0","id":1'
"#;
        let client = Client::launch(command(fixture), REQUEST_TIMEOUT)
            .await
            .unwrap();
        let (_sender, receiver) = tokio::sync::oneshot::channel();
        let query = crate::research::Query::Collections { start: 0 };
        let (client, reply) = client.read_cancellable("group:42", &query, receiver).await;
        assert!(client.is_none());
        assert!(matches!(reply, Err(Problem::Protocol | Problem::Exited)));
    }

    #[test]
    fn portable_bundle_discovery_uses_the_executable_location() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("Linux preview/target");
        let binary = target.join("release/mnemosyne-desktop");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        let jar = target.join("mnemosyne.jar");
        fs::write(&jar, []).unwrap();
        assert_eq!(bundled_jar(&binary), Some(jar));
        assert_eq!(bundled_jar(&target.join("other/desktop")), None);
        let adjacent = binary.with_file_name("mnemosyne.jar");
        fs::write(&adjacent, []).unwrap();
        assert_eq!(bundled_jar(&binary), Some(adjacent));
    }

    #[test]
    fn approved_backend_location_is_listed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.jar");
        fs::write(&path, []).unwrap();
        let config = Config {
            jar: path.to_string_lossy().into_owned(),
            ..Config::default()
        };
        assert_eq!(jar_candidates(&config).first(), Some(&path));
    }

    #[tokio::test]
    async fn startup_cancellation_holds_session_lock_until_the_child_exits() {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("desktop/settings.json");
        let ready = directory.path().join("initialize-sent");
        let eof = directory.path().join("input-closed");
        let leave = directory.path().join("finish-shutdown");
        let lock = session_lock(&profile).unwrap();
        let mut fixture = command(
            r#"read -r line
: > "$READY"
while read -r line; do :; done
: > "$EOF"
while [ ! -f "$LEAVE" ]; do sleep 0.01; done"#,
        );
        fixture
            .env("READY", &ready)
            .env("EOF", &eof)
            .env("LEAVE", &leave);
        let (cancel, canceled) = tokio::sync::oneshot::channel();
        let launch = tokio::spawn(Client::launch_cancellable(
            fixture,
            REQUEST_TIMEOUT,
            Some(lock),
            async {
                let _ = canceled.await;
            },
        ));
        let wait_for = |path: PathBuf| async move {
            timeout(Duration::from_secs(1), async {
                while !path.exists() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
        };
        wait_for(ready).await;
        cancel.send(()).unwrap();
        wait_for(eof).await;
        assert_eq!(session_lock(&profile).unwrap_err(), Problem::SessionOwned);
        fs::write(leave, b"").unwrap();
        assert_eq!(launch.await.unwrap().unwrap_err(), Problem::Canceled);
        assert!(session_lock(&profile).is_ok());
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
