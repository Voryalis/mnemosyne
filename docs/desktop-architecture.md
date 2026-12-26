# Native desktop architecture

The desktop uses one Rust crate. Iced delivers each event to `App::update` in `main.rs`. This is the single point that decides whether to keep working, stop the owned backend, or exit after an operation finishes.

| Area | Source | Responsibility |
| --- | --- | --- |
| Setup | [setup.rs](../desktop/src/setup.rs) | Review discovered JARs, prepare routes and handle keyring changes |
| Settings | [settings.rs](../desktop/src/settings.rs) | Keep draft and approved settings separate, serialize saves and preserve the current theme |
| Session | [session.rs](../desktop/src/session.rs) | Coordinate the launch probe, manual start, discovery, cancellation and shutdown |
| ChatGPT | [tunnel.rs](../desktop/src/tunnel.rs) and [process.rs](../desktop/src/tunnel/process.rs) | Save the opt-in, supervise the profile and report local readiness separately from recent OpenAI errors |
| Research | [reading.rs](../desktop/src/reading.rs) | Select readable libraries, validate evidence requests, track results and restore reading positions |
| Transport | [backend.rs](../desktop/src/backend.rs) | Own the child process and MCP stream. Discard a session after cancellation, timeout or protocol failure |
| Presentation | [view.rs](../desktop/src/view.rs) | Render screens and emit UI events |

## Backend boundary

```mermaid
flowchart LR
    Desktop["Rust / Iced desktop"] -->|"Private MCP stdio"| Java["Owned Java backend"]
    Desktop -->|"Lookup"| Keyring["Linux Secret Service"]
    Desktop --> Settings["Private desktop settings"]
    Java -->|"Read-only discovery"| Zotero["Zotero API"]
    Desktop -->|"Optional"| Tunnel["tunnel-client"]
    Tunnel -->|"Profile command"| Server["Separate stdio server"]
    Server --> Zotero
```

The desktop starts a trusted local Java JAR with `java -jar … stdio` on request or once at launch for an approved profile. It owns both ends of the session and tracks its own child handle. A per-profile operating-system file lock prevents simultaneous desktop-owned sessions in the same profile. The local Java session uses no network listener or HTTP service token. Other deployments retain their own lifecycle.

Readiness requires a valid MCP initialize response with compatible protocol, backend identity, version and tool capability. Automatic and manual connection checks call `refresh_libraries` and display its discovery status and returned permission flags. The Java API groups authentication, proxy and upstream failures under one discovery outcome, which the UI reports with actionable checks.

Tokio runs subprocess I/O away from the event thread. Startup and discovery have bounded waits, frames have a byte cap, and the UI allows one active operation. Canceling startup or a connection check closes the owned session. Startup retains the profile lock while cleaning up the child after cancellation, timeout, or a rejected handshake. Stop sends EOF, waits two seconds, then terminates the owned child if it remains. A three-second process check runs only while an owned session is ready. All process supervision uses the owned child handle.

## Settings and credential boundary

Settings live at `$XDG_CONFIG_HOME/mnemosyne-desktop/settings.json` or `$HOME/.config/mnemosyne-desktop/settings.json`. The app uses a private directory and a mode-0600 atomic replacement. Settings are limited in size and reject unknown fields, credential-bearing proxy URLs, invalid routes and relative configured JAR paths.

Saving backend settings writes an explicit snapshot asynchronously. The next backend start uses that snapshot after a successful write. If the write fails, the previous settings remain active and the edit stays available in the draft. Theme changes apply immediately. Each write reads the current settings under a short-lived profile lock and updates only its own fields. This preserves a backend change or theme selection made in another open window. Invalid or inaccessible settings files are left in place.

For JAR, route and proxy fields, a nonempty saved value takes precedence over the corresponding environment variable. The desktop starts only an absolute JAR path explicitly approved on Overview or in Settings or supplied by `MNEMOSYNE_BACKEND_JAR`. Setup lists the configured and launch-time paths first, followed by the bundled JAR, the working directory’s `target/mnemosyne.jar` and standard installation paths. A discovered path requires review and an explicit save. The Linux archive keeps the executable under `target/release` and its JAR in `target`. An unset proxy uses direct HTTPS. The desktop prefers the key in `ZOTERO_API_KEY` and falls back to the Linux Secret Service entry. The credential travels in the Java child's environment. An unavailable key blocks automatic discovery. Explicit routes may still be used for public reads. The serialized settings and child arguments contain only non-secret configuration.

The desktop starts its owned Java process with a clean environment. It passes the selected Zotero key, library routes, application proxy, read-only access mode, and a short allowlist for executable lookup, locale, home, and temporary files. Enabling maintenance adds the selected state directory and the bundled worker entry point. This excludes inherited write controls, maintenance paths, HTTP credentials, other application secrets, and JVM-injection options. The Java and Python deployments keep their own environment settings for access mode, scoped writes, maintenance state and HTTP transport. Future desktop forms for these settings must retain validation in both the UI and the backend. Local evidence staging and backups stay in the existing private backend state.

Subprocess output is parsed into a narrow model. Raw Java stderr, raw MCP errors and user-supplied settings are excluded from desktop diagnostics. The application logs bounded diagnostic codes. Linux processes running with the same user identity may have access to that user's environment and files, so run trusted JARs and keep the profile and keyring private. No new machine-facing control protocol is exposed.

## Environment discovery and onboarding

The Environment setup screen starts a scan when first opened and keeps the result in memory. Rescan is explicit. Local path and process checks run on a blocking worker away from the GUI. The process check visits at most 4,096 entries with a 200 ms budget. Java and Python probes use registered, root-owned system executables, a clean subprocess environment, a two-second deadline and bounded output.

- **Detected** means an expected path, process, application setting or service registration was found. An MCP or tunnel service file establishes registration only. Proxy hints show presence without exposing endpoints or credentials.
- **Verified** means a system runtime reported a compatible version or Python reported the optional PySocks module. Zotero verification separately requires a successful managed connection and a readable grant.
- **Unavailable** means the bounded check found no supported candidate or could not complete verification.
- **Not configured** means the application uses its default behavior, such as direct HTTPS. **Externally managed** identifies a known MCP or tunnel registration outside desktop supervision.
- **Unauthorized** reports a missing application credential when automatic discovery requires one, or a connection check without a readable library grant. The local scan reports Secret Service and launch-key hints without querying the keyring.

The Linux probe checks registered Zotero launchers, standard data and profile registry locations, conventional bundled and configured backend paths, registered Java and Python, MCP systemd unit locations, Cloudflare configuration locations, proxy environment hints and available display variables. User launcher and service registrations respect the XDG data and configuration directories. Setup refreshes its cached results after backend approval and discards a scan that started against the previous settings. Iced supplies system appearance. Zotero data and profile checks use filesystem metadata only. The scan leaves credential stores, Zotero databases, profile contents and production service files unopened. It only invokes the two fixed runtime version probes.

Environment setup lists a finite set of backend locations from the saved configuration, the launch environment, the checkout, the executable directory and conventional Linux package locations. Choosing a candidate copies its absolute path into the Settings draft. Saving it is a separate action. Automatic personal and group routes are also staged for review. Proxy hints remain informational, and users enter approved proxy endpoints in Settings.

The masked credential field supports an explicit save or replace by button or Enter, and a confirmed removal. The desktop invokes the registered `/usr/bin/secret-tool` directly with fixed MNEMOSYNE attributes and a small session-environment allowlist. Store sends the key through stdin. Lookup, storage and removal have five-second deadlines, capped output and static failure messages. The desktop drops the input when leaving Setup or submitting it. A running Java session keeps the key it received at launch, so a replacement takes effect after restart. An inherited `ZOTERO_API_KEY` keeps precedence. OS-managed process dumps remain an operating-system concern.

On a fresh profile, Overview looks beside the executable and in the archive’s target directory for the packaged JAR. A candidate from the working directory alone cannot trigger this shortcut. Existing paths, library routes, launch overrides for the backend or routes, and pending edits take precedence. **Approve backend** saves the displayed path and automatic personal and group discovery. Approval runs no Java process and makes no Zotero request. Manual configuration remains available in Settings.

At launch, an existing profile with a saved JAR and at least one saved library route attempts one connection after the file check. This includes profiles saved before the startup preference was added. **Settings → Use manual start → Save settings** sets `manual_start` to true for subsequent launches. A newly discovered JAR, a launch environment alone, a settings save or an ordinary rescan cannot start a session. Missing files, credentials or grants leave setup available. A stopped or failed session requires a manual retry during that launch.

**Connect to Zotero** starts the owned backend and checks library access after a successful handshake. Canceling startup clears that request. A missing credential leads to the masked field in Setup. A successful check lists readable libraries with a search action for each. The Overview shortcut for duplicate scanning opens the library selector before running a scan.

## ChatGPT tunnel on Linux

This option requires an existing **mnemosyne** tunnel profile and its ChatGPT connection. The desktop never creates, edits or deletes a profile. Its Java session and the tunnel each use a separate stdio process. Check that the JAR named in the profile still exists, even after upgrading the desktop.

1. Approve the local backend and connect to Zotero. Use a key scoped to read the intended libraries. Save it in **Setup** if you normally enter it in a terminal.
2. Open **Connections → ChatGPT tunnel**. Enter the tunnel runtime key you previously supplied as `CONTROL_PLANE_API_KEY` and choose **Save and enable**. **Enable with existing key** uses an exported key or a previously saved entry. Environment keys take priority. A shortcut launched outside a terminal may have a different environment.
3. Keep the desktop open. **Ready locally** means the local endpoint returned HTTP 200 and `ready`. Ask ChatGPT to list libraries through Mnemosyne to check the full connection. A control-plane warning in the last 30 seconds takes priority over local readiness.
4. **Disable tunnel** stops the desktop-owned process and disables future starts. **Forget stored key** removes the separate runtime key from Linux Secret Service after confirmation. Neither action removes the Zotero key.

The saved `chatgpt` preference defaults to false. With this enabled, a successful discovery of at least one readable library starts `tunnel-client run --profile mnemosyne`. Manual backend startup still requires a Zotero check. The desktop looks for `tunnel-client/mnemosyne.yaml` in the XDG configuration directory (default `~/.config`). It looks for the executable in `~/.local/opt/tunnel-client`, `~/.local/bin`, `/usr/local/bin` and `/usr/bin`. Both files must be protected against group and other writes.

Only enable a trusted profile. The client receives the runtime key, the active session’s Zotero key, library routes, proxy and read-only access mode. The profile controls the actual server command and can override its environment. Inherited HTTPS proxy and bypass variables apply to the tunnel. Linux Secret Service stores the two keys separately. Settings, command arguments and application diagnostics exclude both keys.

The supported health address is `127.0.0.1:8081`. An occupied port prevents startup. Leave externally managed tunnels running or stop them separately before choosing **Retry**. The desktop never adopts a listener. Losing the local session, losing readable grants on recheck, stopping the backend or closing the window stops the owned tunnel. A failed tunnel leaves local browsing available.

## Read-only research

The desktop uses the owned MCP pipe for `list_collections`, `list_references`, `search`, `get_reference`, `list_attachments`, `read_attachment`, `verify_attachment`, `list_notes`, `read_note`, `export_bibtex` and `detect_duplicates`. Read operations require a selected library reported as readable by the connection check. Collection paths use parent keys available on the current page. Lists request 20 items at a time, and duplicate inspection scans the first 100 references. Page navigation remembers visited offsets, including pages shorter than the requested limit. Reference details include copyable citation text and validated HTTP(S) source URLs.

Library audit checks a page of bibliographic records at a time for a blank title, missing named author or blank date. It counts personal and organizational authors. A named creator with no role counts as an author for older records. Explicit editor or translator roles alone do not count. Findings are prompts for review and link to reference details.

Evidence archives lists standalone attachments. Select a Zotero-stored file and supply the 64 hexadecimal digits from a trusted manifest. The Java backend downloads that file, computes its SHA-256 and reports its size, filename, digest and comparison result. The desktop rejects inconsistent results and clears the input on a file or library switch. This checks only the selected file. Full archive and compliance index verification use the bundled worker.

### Private maintenance state

Settings accepts an absolute path to an existing private directory. An empty value disables the worker. On connection the desktop checks the directory permissions and unpacks four embedded Python modules into a separate private temporary directory. The session owns this directory until shutdown. The worker checks state ownership, uses a local lock and scopes backup operations to the active library. Missing or shared directories leave ordinary reading available. A directory change requires a reconnect.

The application calls only `list_backups`, `inspect_backup`, `plan_evidence_archive` and `verify_evidence_archive` through the Java maintenance bridge. Preview creates a local plan containing metadata. It grants no write permission. The desktop checks that the returned plan digest and file digests agree with the preview before reporting successful verification. No restore or apply control is present. The worker may create private lock, plan and backup directories. Its Java deadline is 140 seconds and the desktop allows 155 seconds for maintenance requests.

An attachment read requests up to 2,048 UTF-16 code units from a Zotero-stored file. The desktop checks the attachment key, parent reference, response offset and PDF page before displaying text. It finishes the current page before following a PDF page transition. History keeps the last 256 visited positions so Previous can return to the exact passage, even across a page boundary. Document text stays in memory. The desktop requests no raw file bytes.

**View BibTeX** requests a single record from the selected library. The preview shows up to 4,096 Unicode characters. Only **Copy BibTeX** copies the entire returned entry. The existing MCP frame limit applies.

Only one tool request owns the client at a time. Request IDs discard stale frames, and replies update the screen that requested them. Canceling or timing out closes the owned session because a read may have consumed a partial frame. Stop sends EOF, waits briefly and terminates that child if needed. An ordinary tool rejection uses a static diagnostic and keeps a healthy client available. Result data stays in memory and is cleared on session loss, rediscovery or library selection changes.
