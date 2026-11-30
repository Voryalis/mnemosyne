# Native desktop architecture

The Cargo workspace contains one crate. Iced owns window events and widgets, `main.rs` coordinates messages and asynchronous tasks, `view.rs` renders the desktop, `theme.rs` and `icons.rs` supply shared styles and original vector graphics, `config.rs` handles settings, and `backend.rs` owns process and protocol state. The Maven project and Python worker retain their existing entry points and deployment models.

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

Readiness requires a valid MCP initialize response with compatible protocol, backend identity, version and tool capability. Explicit connection checks call `refresh_libraries` and display its discovery status and returned permission flags. A connected local MCP session alone does not establish Zotero connectivity. The Java API's discovery response does not expose a definitive split between authentication, proxy and upstream failures. The UI reports this as a discovery error with actionable checks. The foundation does not start a tunnel.

Tokio runs subprocess I/O away from the event thread. Startup and discovery have bounded waits, frames have a byte cap, and the UI allows one active operation. Canceling a connection check closes the owned session. Stop sends EOF, waits two seconds, then terminates the owned child if it remains. A three-second process check runs only while an owned session is ready. The desktop never finds or terminates processes by name.

## Settings and credential boundary

Settings live at `$XDG_CONFIG_HOME/mnemosyne-desktop/settings.json` or `$HOME/.config/mnemosyne-desktop/settings.json`. The app uses a private directory and a mode-0600 atomic replacement. Settings are limited in size and reject unknown fields, credential-bearing proxy URLs, invalid routes and relative configured JAR paths.

For JAR, route and proxy fields, a nonempty saved value takes precedence over the corresponding environment variable. JAR lookup then falls back to `target/mnemosyne.jar` under the working directory. An unset proxy uses direct HTTPS. The desktop passes a key from `ZOTERO_API_KEY` if available; otherwise it looks up the Linux Secret Service entry. The credential travels in the Java child's environment. An unavailable key blocks automatic discovery. Explicit routes may still be used for public reads. No secret is part of the serialized settings or child arguments.

This milestone fixes desktop-owned sessions to read-only and clears inherited write controls, maintenance paths and HTTP credentials for that child. The Java and Python deployments keep their environment settings for access mode, scoped writes, maintenance state and HTTP transport. Future desktop forms for these settings must retain validation in both the UI and the backend. Local evidence staging and backups stay in the existing private backend state.

Subprocess output is parsed into a narrow model. Raw Java stderr, raw MCP errors and user-supplied settings are excluded from desktop diagnostics. The application logs bounded diagnostic codes. Linux processes running with the same user identity may have access to that user's environment and files, so run trusted JARs and keep the profile and keyring private. No new machine-facing control protocol is exposed.
