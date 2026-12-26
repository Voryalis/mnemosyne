use super::{Event, Status};
use crate::{backend::Access, keyring};
use iced::futures::{SinkExt, channel::mpsc::Sender};
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    env,
    io::{ErrorKind, Read, Write},
    net::{SocketAddr, TcpStream},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader},
    process::{Child, Command},
    sync::{oneshot, watch},
    time::{sleep, timeout},
};

const ADDRESS: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 8081);
const PROBE_TIMEOUT: Duration = Duration::from_millis(350);

fn executable(home: &Path) -> Option<PathBuf> {
    [
        home.join(".local/opt/tunnel-client/tunnel-client"),
        home.join(".local/bin/tunnel-client"),
        PathBuf::from("/usr/local/bin/tunnel-client"),
        PathBuf::from("/usr/bin/tunnel-client"),
    ]
    .into_iter()
    .find(|path| {
        path.metadata().is_ok_and(|meta| {
            meta.is_file()
                && meta.permissions().mode() & 0o111 != 0
                && meta.permissions().mode() & 0o022 == 0
        })
    })
}

fn command(access: Access, key: String) -> Result<Command, Status> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or(Status::MissingProfile)?;
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let profile = config.join("tunnel-client/mnemosyne.yaml");
    if !profile
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o022 == 0)
    {
        return Err(Status::MissingProfile);
    }
    let mut command = Command::new(executable(&home).ok_or(Status::MissingClient)?);
    access.configure(&mut command);
    command
        .current_dir(home)
        .args(["run", "--profile", "mnemosyne"])
        .env("XDG_CONFIG_HOME", config)
        .env("CONTROL_PLANE_API_KEY", key);
    for name in ["HTTPS_PROXY", "https_proxy", "NO_PROXY", "no_proxy"] {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }
    Ok(command)
}

// An occupied port is never permission to stop or adopt someone else's process.
fn vacant(address: SocketAddr) -> bool {
    matches!(
        TcpStream::connect_timeout(&address, PROBE_TIMEOUT),
        Err(error) if error.kind() == ErrorKind::ConnectionRefused
    )
}

fn ready(address: SocketAddr) -> std::io::Result<bool> {
    let mut stream = TcpStream::connect_timeout(&address, PROBE_TIMEOUT)?;
    stream.set_write_timeout(Some(PROBE_TIMEOUT))?;
    stream
        .write_all(b"GET /readyz HTTP/1.1\r\nHost: 127.0.0.1:8081\r\nConnection: close\r\n\r\n")?;
    let mut data = [0; 4096];
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut used = 0;
    while used < data.len() && Instant::now() < deadline {
        stream.set_read_timeout(Some(PROBE_TIMEOUT))?;
        let count = stream.read(&mut data[used..])?;
        if count == 0 {
            break;
        }
        used += count;
    }
    let response = String::from_utf8_lossy(&data[..used]);
    Ok(response
        .split_once("\r\n\r\n")
        .is_some_and(|(header, body)| {
            header.starts_with("HTTP/1.1 200 ") && body.trim() == "ready"
        }))
}

// Drain both pipes without retaining or displaying the client's logs. In particular,
// /readyz can still return 200 during a control-plane TLS timeout.
async fn warnings(pipe: impl AsyncRead + Unpin, signal: watch::Sender<Option<Instant>>) {
    let mut reader = BufReader::new(pipe);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader).take(8192).read_until(b'\n', &mut line).await {
            Err(_) | Ok(0) => break,
            Ok(_) => {}
        }
        if let Ok(entry) = serde_json::from_slice::<serde_json::Value>(&line)
            && entry["component"] == "controlplane"
            && matches!(entry["level"].as_str(), Some("WARN" | "ERROR"))
        {
            signal.send_replace(Some(Instant::now()));
        }
    }
}

async fn shutdown(child: &mut Child) {
    // The client may have launched its own stdio JVM. Signal only our new process group.
    if let Some(group) = child.id().and_then(|id| Pid::from_raw(id as i32)) {
        let _ = kill_process_group(group, Signal::TERM);
        if timeout(Duration::from_secs(2), child.wait()).await.is_ok() {
            return;
        }
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.kill().await;
}

async fn monitor(
    address: SocketAddr,
    mut command: Command,
    mut cancel: oneshot::Receiver<()>,
    output: &mut Sender<Event>,
) -> Status {
    let mut child = match command
        .process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return Status::MissingClient,
    };
    drop(command);
    let (signal, recent) = watch::channel(None);
    let stdout = tokio::spawn(warnings(child.stdout.take().unwrap(), signal.clone()));
    let stderr = tokio::spawn(warnings(child.stderr.take().unwrap(), signal));
    let checks = async {
        let start = Instant::now();
        let mut last = Status::Starting;
        loop {
            let up = tokio::task::spawn_blocking(move || ready(address).unwrap_or(false))
                .await
                .unwrap_or(false);
            let status = if recent
                .borrow()
                .is_some_and(|time| time.elapsed().as_secs() < 30)
            {
                Status::NetworkWarning
            } else if up {
                Status::LocalReady
            } else if last == Status::Starting && start.elapsed().as_secs() < 12 {
                Status::Starting
            } else {
                Status::Unready
            };
            if status != last {
                if output.send(Event::Progress(status)).await.is_err() {
                    return;
                }
                last = status;
            }
            sleep(Duration::from_secs(2)).await;
        }
    };
    let status = tokio::select! {
        _ = &mut cancel => Status::Idle,
        () = checks => Status::Idle,
        _ = child.wait() => Status::Exited,
    };
    if status == Status::Idle {
        shutdown(&mut child).await;
    }
    stdout.abort();
    stderr.abort();
    status
}

pub(super) async fn run(
    access: Access,
    mut cancel: oneshot::Receiver<()>,
    output: &mut Sender<Event>,
) -> Status {
    let prepare = async {
        if !tokio::task::spawn_blocking(|| vacant(ADDRESS))
            .await
            .unwrap_or(false)
        {
            return Err(Status::Occupied);
        }
        let key = match env::var("CONTROL_PLANE_API_KEY") {
            Ok(key) if !key.is_empty() => key,
            _ => keyring::runtime_key().await.ok_or(Status::MissingKey)?,
        };
        tokio::task::spawn_blocking(move || command(access, key))
            .await
            .unwrap_or(Err(Status::Exited))
    };
    let result = tokio::select! {
        biased;
        _ = &mut cancel => return Status::Idle,
        result = prepare => result,
    };
    match result {
        Ok(command) => monitor(ADDRESS, command, cancel, output).await,
        Err(status) => status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    #[test]
    fn only_a_ready_response_passes_and_a_listener_is_never_vacant() {
        for (code, body, expected) in [
            (200, "ready", true),
            (200, "other", false),
            (503, "ready", false),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            assert!(!vacant(address));
            drop(listener.accept().unwrap());
            let server = thread::spawn(move || {
                let (mut client, _) = listener.accept().unwrap();
                let mut request = [0; 128];
                let count = client.read(&mut request).unwrap();
                assert!(request[..count].starts_with(b"GET /readyz "));
                write!(client, "HTTP/1.1 {code} Test\r\n\r\n{body}").unwrap();
            });
            assert_eq!(ready(address).unwrap(), expected);
            server.join().unwrap();
        }
    }

    #[tokio::test]
    async fn control_plane_warning_survives_noisy_logs() {
        let (sender, receiver) = watch::channel(None);
        let mut bytes = vec![b'x'; 20000];
        bytes.extend_from_slice(
            b"\n{\"component\":\"controlplane\",\"level\":\"WARN\",\"msg\":\"poll failed\"}\n",
        );
        warnings(bytes.as_slice(), sender).await;
        assert!(receiver.borrow().is_some());
    }

    #[tokio::test]
    async fn cancellation_reaps_the_owned_client_and_exit_is_reported() {
        let (mut output, _events) = iced::futures::channel::mpsc::channel(4);
        let (stop, cancel) = oneshot::channel();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "exec sleep 30"]);
        let send = async {
            sleep(Duration::from_millis(100)).await;
            stop.send(()).unwrap();
        };
        let port = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = port.local_addr().unwrap();
        drop(port);
        let run = monitor(address, command, cancel, &mut output);
        let (status, ()) = timeout(Duration::from_secs(5), async { tokio::join!(run, send) })
            .await
            .unwrap();
        assert_eq!(status, Status::Idle);
        let (_stop, cancel) = oneshot::channel();
        let failed = Command::new("/bin/false");
        let result = monitor(address, failed, cancel, &mut output).await;
        assert_eq!(result, Status::Exited);
    }
}
