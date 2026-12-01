use crate::{backend, config::Config};
use std::{
    env, fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

#[derive(Clone, Copy)]
pub enum Status {
    Detected,
    Verified,
    Unavailable,
    Unauthorized,
    NotConfigured,
    External,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Detected => "Detected",
            Self::Verified => "Verified",
            Self::Unavailable => "Unavailable",
            Self::Unauthorized => "Unauthorized",
            Self::NotConfigured => "Not configured",
            Self::External => "Externally managed",
        }
    }
}

pub struct Finding {
    pub component: &'static str,
    pub status: Status,
    pub detail: &'static str,
}

pub struct Report {
    pub findings: Vec<Finding>,
    pub jars: Vec<PathBuf>,
}

fn finding(component: &'static str, status: Status, detail: &'static str) -> Finding {
    Finding {
        component,
        status,
        detail,
    }
}

fn detected(
    component: &'static str,
    present: bool,
    yes: &'static str,
    no: &'static str,
) -> Finding {
    if present {
        finding(component, Status::Detected, yes)
    } else {
        finding(component, Status::Unavailable, no)
    }
}

fn configured_env(key: &str) -> bool {
    env::var_os(key).is_some_and(|value| !value.is_empty())
}

fn home_path(key: &str, suffix: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join(suffix))
}

fn xdg_path(key: &str, fallback_base: &str, suffix: &str) -> Option<PathBuf> {
    home_path(key, suffix)
        .or_else(|| home_path("HOME", fallback_base).map(|base| base.join(suffix)))
}

fn any_file(paths: &[&str]) -> bool {
    paths.iter().any(|path| Path::new(path).is_file())
}

fn zotero_running() -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_millis(200);
    entries
        .take(4096)
        .take_while(|_| Instant::now() < deadline)
        .flatten()
        .any(|entry| {
            entry
                .file_name()
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
                && fs::read_link(entry.path().join("exe")).is_ok_and(|exe| {
                    exe.file_name()
                        .is_some_and(|name| name == "zotero" || name == "zotero-bin")
                })
        })
}

fn local_findings(config: &Config, has_candidate: bool) -> Vec<Finding> {
    let user_flatpak = xdg_path(
        "XDG_DATA_HOME",
        ".local/share",
        "flatpak/exports/share/applications/org.zotero.Zotero.desktop",
    );
    let native_zotero = any_file(&[
        "/usr/bin/zotero",
        "/opt/zotero/zotero",
        "/usr/share/applications/zotero.desktop",
    ]) || xdg_path(
        "XDG_DATA_HOME",
        ".local/share",
        "applications/zotero.desktop",
    )
    .is_some_and(|path| path.is_file());
    let flatpak =
        Path::new("/var/lib/flatpak/exports/share/applications/org.zotero.Zotero.desktop")
            .is_file()
            || user_flatpak.is_some_and(|path| path.is_file());
    let data = ["Zotero", ".var/app/org.zotero.Zotero/Zotero"]
        .into_iter()
        .any(|location| home_path("HOME", location).is_some_and(|path| path.is_dir()));
    let profiles = [
        ".zotero/zotero/profiles.ini",
        ".var/app/org.zotero.Zotero/.zotero/zotero/profiles.ini",
    ]
    .iter()
    .any(|path| home_path("HOME", path).is_some_and(|path| path.is_file()));
    let packaged = env::current_exe().is_ok_and(|exe| {
        exe.parent()
            .is_some_and(|dir| dir.join("mnemosyne.jar").is_file())
    }) || any_file(&[
        "/usr/share/mnemosyne/mnemosyne.jar",
        "/opt/mnemosyne/mnemosyne.jar",
    ]);
    let configured_worker = env::var_os("MNEMOSYNE_MAINTENANCE_SCRIPT")
        .map(PathBuf::from)
        .is_some_and(|path| path.is_absolute() && path.is_file());
    let registered_mcp = any_file(&[
        "/etc/systemd/system/mnemosyne.service",
        "/etc/systemd/user/mnemosyne.service",
        "/usr/lib/systemd/system/mnemosyne.service",
        "/usr/lib/systemd/user/mnemosyne.service",
    ]) || xdg_path(
        "XDG_CONFIG_HOME",
        ".config",
        "systemd/user/mnemosyne.service",
    )
    .is_some_and(|path| path.is_file());
    let tunnel = any_file(&[
        "/etc/cloudflared/config.yml",
        "/etc/cloudflared/config.yaml",
        "/etc/systemd/system/cloudflared.service",
        "/usr/lib/systemd/system/cloudflared.service",
    ]) || xdg_path(
        "XDG_CONFIG_HOME",
        ".config",
        "systemd/user/cloudflared.service",
    )
    .is_some_and(|path| path.is_file())
        || [".cloudflared/config.yml", ".cloudflared/config.yaml"]
            .iter()
            .any(|path| home_path("HOME", path).is_some_and(|path| path.is_file()));
    let app_proxy = !config.proxy.is_empty() || configured_env("MNEMOSYNE_PROXY");
    let system_proxy = [
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "ALL_PROXY",
        "https_proxy",
        "http_proxy",
        "all_proxy",
    ]
    .iter()
    .any(|name| configured_env(name))
        || xdg_path("XDG_CONFIG_HOME", ".config", "kioslaverc").is_some_and(|path| path.is_file());
    let wayland = configured_env("WAYLAND_DISPLAY") || configured_env("WAYLAND_SOCKET");
    let x11 = configured_env("DISPLAY");
    vec![
        detected(
            "Native Zotero",
            native_zotero,
            "Standard launcher or installation found",
            "No standard native installation found",
        ),
        detected(
            "Flatpak Zotero",
            flatpak,
            "Zotero Flatpak launcher found",
            "No standard Flatpak installation found",
        ),
        detected(
            "Running Zotero",
            zotero_running(),
            "Zotero process found",
            "No Zotero executable seen in the bounded process check",
        ),
        detected(
            "Zotero data and profiles",
            data || profiles,
            match (data, profiles) {
                (true, true) => "Standard data directory and profile registry found",
                (true, false) => "Standard data directory found",
                _ => "Profile registry found",
            },
            "No standard data directory or profile registry found",
        ),
        detected(
            "Existing MNEMOSYNE",
            packaged || registered_mcp,
            "Packaged installation or service registration found",
            "No packaged installation or service registration found",
        ),
        detected(
            "Backend JAR",
            has_candidate,
            if backend::jar_path(config).is_some() {
                "The saved or default path is available. Other candidates require review."
            } else {
                "A candidate is available to review and save before use."
            },
            "No configured, bundled or checkout JAR found",
        ),
        detected(
            "Python maintenance worker",
            configured_worker || Path::new("scripts/zotero_mcp.py").is_file(),
            "Configured or checkout worker file found",
            "No configured or checkout worker file found",
        ),
        if registered_mcp {
            finding(
                "MCP service",
                Status::External,
                "Service registration found. Running state is unverified",
            )
        } else {
            finding(
                "MCP service",
                Status::Unavailable,
                "No known service registration found",
            )
        },
        if tunnel {
            finding(
                "Cloudflare tunnel",
                Status::External,
                "Known configuration or service file found",
            )
        } else {
            finding(
                "Cloudflare tunnel",
                Status::Unavailable,
                "No known tunnel configuration found",
            )
        },
        detected(
            "Linux Secret Service",
            Path::new("/usr/bin/secret-tool").is_file()
                && configured_env("DBUS_SESSION_BUS_ADDRESS"),
            "Client and session bus detected. Keyring access is unverified",
            "Client or session bus unavailable",
        ),
        detected(
            "Zotero launch key",
            configured_env("ZOTERO_API_KEY"),
            "Application key is configured. Verify through the managed connection",
            "No launch key detected. The managed connection can look up an application key in Secret Service",
        ),
        if app_proxy {
            finding(
                "MNEMOSYNE proxy",
                Status::Detected,
                "An application setting is present. Use Check Zotero to verify",
            )
        } else {
            finding(
                "MNEMOSYNE proxy",
                Status::NotConfigured,
                "Direct HTTPS is the default",
            )
        },
        detected(
            "System proxy hints",
            system_proxy,
            "Environment or desktop configuration detected. Review in Settings",
            "No supported environment or desktop hints found",
        ),
        detected(
            "Display environment",
            wayland || x11,
            match (wayland, x11) {
                (true, true) => "Wayland and X11 are available to this launch",
                (true, false) => "Wayland is available to this launch",
                _ => "X11 is available to this launch",
            },
            "No display variables found",
        ),
    ]
}

async fn system_probe(path: &str, args: &[&str]) -> Option<String> {
    // Probe only fixed system registrations. The desktop's configurable launch path is separate.
    let executable = fs::canonicalize(path).ok()?;
    if !executable.starts_with("/usr/bin") && !executable.starts_with("/usr/lib/jvm") {
        return None;
    }
    if !executable.ancestors().all(|path| {
        fs::metadata(path).is_ok_and(|meta| meta.uid() == 0 && meta.mode() & 0o022 == 0)
    }) {
        return None;
    }
    let mut child = Command::new(executable)
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut output = child.stdout.take()?.take(4097);
    timeout(Duration::from_secs(2), async {
        let mut bytes = Vec::new();
        output.read_to_end(&mut bytes).await.ok()?;
        if bytes.len() > 4096 || !child.wait().await.ok()?.success() {
            return None;
        }
        String::from_utf8(bytes).ok()
    })
    .await
    .ok()?
}

fn java_supported(output: &str) -> bool {
    output
        .split_whitespace()
        .nth(1)
        .and_then(|version| version.split(['.', '-']).next())
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 21)
}

pub async fn discover(config: Config) -> Report {
    let (local, java, python) = tokio::join!(
        tokio::task::spawn_blocking(move || {
            let jars = backend::jar_candidates(&config);
            (local_findings(&config, !jars.is_empty()), jars)
        }),
        system_probe("/usr/bin/java", &["--version"]),
        system_probe(
            "/usr/bin/python3",
            &[
                "-I",
                "-S",
                "-c",
                "import importlib.machinery, site, sys; print(int(sys.version_info >= (3, 10)), int(importlib.machinery.PathFinder.find_spec('socks', site.getsitepackages()) is not None))"
            ]
        ),
    );
    let (mut report, jars) = local.unwrap_or_default();
    report.push(if java.as_deref().is_some_and(java_supported) {
        finding(
            "Java runtime",
            Status::Verified,
            "Registered Java meets the version 21 minimum",
        )
    } else {
        finding(
            "Java runtime",
            Status::Unavailable,
            "Compatible registered Java could not be verified",
        )
    });
    let python = python.as_deref().map(str::trim);
    report.push(if matches!(python, Some("1 0" | "1 1")) {
        finding(
            "Python runtime",
            Status::Verified,
            "System Python meets the version 3.10 minimum",
        )
    } else {
        finding(
            "Python runtime",
            Status::Unavailable,
            "Compatible registered Python could not be verified",
        )
    });
    report.push(if python == Some("1 1") {
        finding(
            "PySocks",
            Status::Verified,
            "Optional SOCKS5 maintenance dependency is present in system Python",
        )
    } else {
        finding(
            "PySocks",
            Status::Unavailable,
            "Optional dependency not found in compatible system Python",
        )
    });
    Report {
        findings: report,
        jars,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_requires_version_21_or_later() {
        assert!(java_supported("openjdk 21.0.13 2026-10-20"));
        assert!(java_supported("java 25-ea"));
        assert!(!java_supported("openjdk 17.0.4"));
        assert!(!java_supported("unexpected output"));
    }

    #[tokio::test]
    async fn missing_system_registration_is_unavailable() {
        assert!(
            system_probe("/usr/bin/mnemosyne-absent-fixture", &[])
                .await
                .is_none()
        );
    }
}
