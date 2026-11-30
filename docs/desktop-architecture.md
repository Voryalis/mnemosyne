# Native desktop architecture

The Cargo workspace contains one crate. Iced owns window events and widgets, `main.rs` coordinates messages and asynchronous tasks, `view.rs` renders the desktop, `theme.rs` and `icons.rs` supply shared styles and original vector graphics, `config.rs` handles settings, `layout.rs` defines logical width breakpoints, `environment.rs` owns bounded Linux discovery, and `backend.rs` owns process and protocol state. The Maven project and Python worker retain their existing entry points and deployment models.

## Backend boundary

```mermaid
flowchart LR
    Desktop["Rust / Iced desktop"] -->|"Private MCP stdio"| Java["Owned Java backend"]
    Desktop -->|"Lookup"| Keyring["Linux Secret Service"]
    Desktop --> Settings["Private desktop settings"]
    Java -->|"Read-only discovery"| Zotero["Zotero API"]
    External["Existing MCP deployments"] --> Zotero
```

The desktop starts a trusted local Java JAR with `java -jar … stdio` on explicit request. It owns both ends of the session and tracks its own child handle. A per-profile operating-system file lock prevents simultaneous desktop-owned sessions in the same profile. The desktop uses no network listener or HTTP service token. External MCP deployments and tunnels are independently managed. A separate stdio process has no local port conflict with them.

Readiness requires a valid MCP initialize response with compatible protocol, backend identity, version and tool capability. Explicit connection checks call `refresh_libraries` and display its discovery status and returned permission flags. Use the separate discovery check to verify Zotero connectivity. The Java API groups authentication, proxy and upstream failures under one discovery outcome, which the UI reports with actionable checks. Manage tunnels externally.

Tokio runs subprocess I/O away from the event thread. Startup and discovery have bounded waits, frames have a byte cap, and the UI allows one active operation. Canceling a connection check closes the owned session. Stop sends EOF, waits two seconds, then terminates the owned child if it remains. A three-second process check runs only while an owned session is ready. All process supervision uses the owned child handle.

## Settings and credential boundary

Settings live at `$XDG_CONFIG_HOME/mnemosyne-desktop/settings.json` or `$HOME/.config/mnemosyne-desktop/settings.json`. The app uses a private directory and a mode-0600 atomic replacement. Settings are limited in size and reject unknown fields, credential-bearing proxy URLs, invalid routes and relative configured JAR paths.

For JAR, route and proxy fields, a nonempty saved value takes precedence over the corresponding environment variable. JAR lookup then falls back to `target/mnemosyne.jar` under the working directory. An unset proxy uses direct HTTPS. The desktop prefers the key in `ZOTERO_API_KEY` and falls back to the Linux Secret Service entry. The credential travels in the Java child's environment. An unavailable key blocks automatic discovery. Explicit routes may still be used for public reads. The serialized settings and child arguments contain only non-secret configuration.

This milestone fixes desktop-owned sessions to read-only and clears inherited write controls, maintenance paths and HTTP credentials for that child. The Java and Python deployments keep their environment settings for access mode, scoped writes, maintenance state and HTTP transport. Future desktop forms for these settings must retain validation in both the UI and the backend. Local evidence staging and backups stay in the existing private backend state.

Subprocess output is parsed into a narrow model. Raw Java stderr, raw MCP errors and user-supplied settings are excluded from desktop diagnostics. The application logs bounded diagnostic codes. Linux processes running with the same user identity may have access to that user's environment and files, so run trusted JARs and keep the profile and keyring private. No new machine-facing control protocol is exposed.

## Environment discovery and onboarding

The Environment setup screen starts a scan when first opened and keeps the result in memory. Rescan is explicit. Local path and process checks run on a blocking worker away from the GUI. The process check visits at most 4,096 entries with a 200 ms budget. Java and Python probes use registered, root-owned system executables, a clean subprocess environment, a two-second deadline and bounded output.

- **Detected** means an expected path, process, application setting or service registration was found. An MCP or tunnel service file establishes registration only. Proxy hints show presence without exposing endpoints or credentials.
- **Verified** means a system runtime reported a compatible version or Python reported the optional PySocks module. Zotero verification separately requires a successful managed connection and a readable grant.
- **Unavailable** means the bounded check found no supported candidate or could not complete verification.
- **Unauthorized** reports a missing application credential when automatic discovery requires one, or a connection check without a readable library grant. The local scan reports Secret Service and launch-key hints without querying the keyring.

The Linux probe checks registered Zotero launchers, standard data and profile registry locations, conventional bundled and configured backend paths, registered Java and Python, MCP systemd unit locations, Cloudflare configuration locations, proxy environment hints and available display variables. Iced supplies system appearance. Zotero data and profile checks use filesystem metadata only. The scan leaves credential stores, Zotero databases, profile contents and production service files unopened. It only invokes the two fixed runtime version probes.

From setup, users can prepare automatic personal and group routes in the draft, review and explicitly save them in Settings, and use Connections to start a read-only managed session and check its effective connection. Saved custom routes stay active until the user saves a replacement and restarts the owned backend. The current setup screen also links directly to manual settings.

The full graphical onboarding milestone will add a review screen for discovered backend and proxy candidates, explicit approval before adopting an existing configuration, authorization guidance, OS keyring entry, and connection verification before opening Research. Verification will use only authorized libraries and the approved proxy. Externally managed MCP and tunnel processes stay outside desktop supervision. Future tunnel integration needs ownership and duplicate-instance checks before it may start one. Distribution will prefer bundled components before retiring Java and Python runtime discovery as the Rust migration completes.
