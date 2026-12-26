<div align="center">

# MNEMOSYNE

*Μνημοσύνη — Memory*

**A Zotero-native research and library maintenance server for AI assistants, with a native desktop preview.**

[![Java 21](https://img.shields.io/badge/Java-21-303846)](https://adoptium.net/temurin/releases/?version=21)
[![Python 3.10+](https://img.shields.io/badge/Python-3.10%2B-303846)](https://www.python.org/)
[![Backend CI](https://github.com/Voryalis/mnemosyne/actions/workflows/maven.yml/badge.svg)](https://github.com/Voryalis/mnemosyne/actions/workflows/maven.yml)
[![Desktop CI](https://github.com/Voryalis/mnemosyne/actions/workflows/desktop.yml/badge.svg)](https://github.com/Voryalis/mnemosyne/actions/workflows/desktop.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-303846)](LICENSE)
[![Ko-fi](https://img.shields.io/badge/Support-Ko--fi-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/voryalis)

[Desktop preview v0.1.2](#native-desktop-preview) · [Start here](#quick-start) · [Capabilities](#capabilities) · [Maintenance](#library-maintenance) · [Deployment](docs/deployment.md) · [Validation](#validation)

</div>

---

## What is Mnemosyne?

Named after the Greek personification of memory, Mnemosyne connects an AI assistant to the research already stored in Zotero. Instead of repeatedly uploading papers, an authorized assistant can discover references, retrieve source material, cite documents with precise locators, and prepare controlled library maintenance operations.

Mnemosyne implements the Model Context Protocol (MCP) using Java 21 and the Zotero Web API v3. A separate Python worker provides maintenance, evidence archiving, and recovery. The server defaults to read-only access.

### Capabilities

| Discover & retrieve | Maintain & verify |
| --- | --- |
| Personal and group library discovery | Bibliographic duplicate detection |
| Metadata and indexed full-text search | Reviewed consolidation plans |
| PDF, DOCX, XLSX and text extraction | Exact duplicate child-note cleanup |
| Bibliographic citations and BibTeX | Backup inspection and guarded recovery |
| Chunked attachment retrieval | Reviewed AI-use evidence archiving |
| Page and spreadsheet-cell locators | Independent SHA-256 verification |

### Architecture

```text
AI assistant / MCP client
          |
          v
   Java MCP server ------> Zotero Web API v3
          |                         |
          v                         v
   Python worker           Personal / group libraries
          |
          v
   Private plans, backups and staged evidence
```

Java and Python support direct HTTPS, HTTP CONNECT and SOCKS5 connections to Zotero. SOCKS5 destination DNS is resolved at the proxy. The optional Python SOCKS dependency is required only for SOCKS-based maintenance.

## Quick start

**Requirements:** Java 21 JDK, Maven 3.9+, Git. Maintenance additionally requires Python 3.10+ on a POSIX host.

```sh
git clone https://github.com/Voryalis/mnemosyne.git
cd mnemosyne
mvn clean verify
```

The executable is `target/mnemosyne.jar`.

Create a [Zotero API key](https://www.zotero.org/settings/keys) with read access to the intended libraries. Enable group access where appropriate. Libraries and files must be synchronized to Zotero. For initial setup, leave write access disabled.

<details>
<summary>Bash configuration</summary>

```bash
read -rsp 'Zotero API key: ' ZOTERO_API_KEY
printf '\n'
export ZOTERO_API_KEY
export ZOTERO_USER_ID=auto
export ZOTERO_GROUP_IDS=auto
java -jar target/mnemosyne.jar stdio
```

</details>

<details>
<summary>Fish configuration</summary>

```fish
read --silent --export --prompt-str 'Zotero API key: ' ZOTERO_API_KEY
set -gx ZOTERO_USER_ID auto
set -gx ZOTERO_GROUP_IDS auto
java -jar target/mnemosyne.jar stdio
```

</details>

A stdio server waits for MCP protocol messages. Configure your MCP client to launch it with an absolute JAR path and provide credentials through the client's private environment or secret configuration.

```json
{
  "mcpServers": {
    "mnemosyne": {
      "command": "java",
      "args": ["-jar", "/absolute/path/to/mnemosyne.jar", "stdio"]
    }
  }
}
```

### Connection settings

| Variable | Purpose |
| --- | --- |
| `ZOTERO_API_KEY` | Read-scoped key by default; optional for public reads |
| `ZOTERO_USER_ID` | Numeric user ID or `auto` |
| `ZOTERO_GROUP_IDS` | Comma-separated group IDs or `auto` |
| `MNEMOSYNE_PROXY` | Unset for direct HTTPS; `http://host:port`, `socks5h://host:port` or `socks5://host:port` |
| `MNEMOSYNE_PORT` | Streamable HTTP port; default `8080` |
| `MNEMOSYNE_HTTP_TOKEN` | Required HTTP bearer token; 32–256 URL-safe characters |

Automatic discovery refreshes approximately every five minutes. Call `refresh_libraries` to refresh immediately. Explicit numeric IDs provide fixed routes; automatic discovery and fixed routes can be combined. If discovery fails, discovered permissions are cleared and explicit routes remain available subject to Zotero authorization.

### Connect ChatGPT

For private libraries, deploy through an authenticated MCP gateway with reachable HTTPS and OAuth, or use an authorized tunnel deployment. The local stdio process alone is not a public MCP endpoint.

For the HTTP gateway approach:

1. Generate a separate upstream service token using `openssl rand -hex 32`.
2. Configure `MNEMOSYNE_HTTP_TOKEN` and launch `java -jar target/mnemosyne.jar http`. The server binds to `127.0.0.1:8080/mcp`.
3. Configure HTTPS, OAuth discovery and intended-user authorization at the gateway.
4. In an eligible ChatGPT workspace, configure the custom MCP app and complete authentication.
5. Verify discovery, search and retrieval using a test library before exposing private records.

See the [deployment guide](docs/deployment.md) and [OpenAI connection guide](https://developers.openai.com/apps-sdk/deploy/connect-chatgpt/). Workspace policies determine availability. Selected source content is sent to the connected assistant as tool results.

## Research interface

Mnemosyne exposes 28 tools: 20 research and inspection tools, and eight maintenance and recovery tools.

| Tool | Purpose |
| --- | --- |
| `list_libraries`, `refresh_libraries` | Discover libraries and effective permissions |
| `search`, `fetch` | Find references and retrieve citation-ready metadata |
| `list_references`, `get_reference`, `list_items` | Browse references and other Zotero item types |
| `list_collections` | Inspect collection hierarchy |
| `search_full_text`, `read_indexed_text` | Search and retrieve synchronized text |
| `list_attachments`, `read_attachment` | Inspect attachments and extract text |
| `download_attachment`, `verify_attachment` | Retrieve binary chunks and verify SHA-256 |
| `list_notes`, `list_standalone_notes`, `read_note` | Retrieve notes and source metadata |
| `detect_duplicates` | Find candidate matches by DOI, URL or normalized title |
| `export_bibtex` | Export Zotero-generated BibTeX |
| `get_source` | Retrieve source links and parent bibliographic fields |

Example prompts:

> Search Zotero for collective memory. Retrieve the most relevant references, then read the first two physical PDF pages of the selected paper and cite the source metadata.

> Find candidate duplicate references in the selected group. Prepare a consolidation preview only; do not apply changes.

### Retrieval conventions

- Library aliases: `personal` and `group:<id>`. Specify an alias when working across groups; maintenance always requires one.
- Pagination: continue with `nextStart` as `start`; null ends the list. Default list size is 20, maximum 100 (50 for BibTeX). Duplicate detection scans 200 references by default, up to 500.
- Text: continue with `nextOffset`; default chunk size 6,000 UTF-16 units, maximum 16,000. PDF pages are physical and 1-based; verify printed page numbers independently.
- Binary files: decode each Base64 chunk separately, concatenate in offset order, and carry the first SHA-256 digest as `expectedSha256`. Compare the reconstructed file hash with a trusted digest.

## Library maintenance

Maintenance is a separate, explicitly authorized workflow, not an automatic consequence of searching.

```text
Select library -> Preview plan -> Review changes
                                      |
                                      v
Explicit confirmation -> Private backup -> Apply and verify
                                               |
                                               v
                                      Inspect / guarded recovery
```

### Enable the worker

| Variable | Purpose |
| --- | --- |
| `MNEMOSYNE_MAINTENANCE_SCRIPT` | Absolute path to trusted `scripts/zotero_mcp.py` |
| `MNEMOSYNE_MAINTENANCE_DIR` | Private service-owned state directory, mode `0700` |
| `MNEMOSYNE_ACCESS_MODE` | `read-only` by default; `read-write` for approved mutations |
| `MNEMOSYNE_WRITE_LIBRARIES` | Explicit alias allowlist or `auto` for authorized discovered libraries |

Keep the worker modules beside the entrypoint. In write mode, prefer a fixed allowlist where future groups must not automatically become writable. The worker rechecks current upstream permissions, including group role and editing policy, before maintenance.

### SOCKS5 setup

For SOCKS deployments, install PySocks into the service interpreter. Direct and HTTP CONNECT deployments need no additional Python package.

```sh
python3 -m venv .venv
.venv/bin/python -m pip install -r requirements-socks.txt
.venv/bin/python3 -I -c 'import socks; print(socks.__version__)'
```

Put the virtual environment's `bin` directory first on the service's `PATH`. Both `socks5://` and `socks5h://` use proxy-side destination DNS. TLS certificate and hostname verification remain enabled. Python supports custom CA configuration through `SSL_CERT_FILE` or `SSL_CERT_DIR`.

When updating an existing deployment, rebuild the actual checkout referenced by the service or tunnel, deploy the matching Python scripts, and restart the supervisor. Avoid running multiple tunnel instances or mixing development and deployment checkouts.

### Maintenance tools

| Tool | Operation |
| --- | --- |
| `plan_duplicate_consolidation` | Preview ordered reference consolidation; first key retained |
| `plan_child_note_cleanup` | Preview exact duplicate child notes; optional active top-level parent keys |
| `plan_evidence_archive` | Preview operator-staged reviewed evidence |
| `verify_evidence_archive` | Independently verify stored evidence and its index |
| `list_backups` | List private backup summaries |
| `inspect_backup` | Inspect an existing backup |
| `plan_backup_recovery` | Preview guarded restoration |
| `apply_maintenance_plan` | Apply an explicitly confirmed plan |

Review proposed changes, conflicts and affected keys before approval. A mutation requires write mode, an authorized library, current Zotero permissions, a valid plan ID and the exact confirmation phrase. Plans expire after 30 minutes and cannot begin applying twice. A private backup is saved before the first write.

Consolidation preserves populated retained fields, unions tags and collections, and moves children with version checks. Optional trash operations are reversible while the items remain in Zotero trash. Cleanup excludes protected evidence and conflicting or linked notes. Recovery stops when the current state differs from the expected backup state.

### Evidence integrity

Evidence archiving uses reviewed UTF-8 files and a manifest staged in a private directory under `$MNEMOSYNE_MAINTENANCE_DIR/evidence/<manifestId>`. The manifest ID is 32 lowercase hexadecimal digits. Supply the existing **AI-use logs** root collection key. Protected evidence includes its collection hierarchy, recognized evidence markers and compliance tags.

The Python CLIs also support standalone workflows:

- [Maintenance CLI](docs/zotero-maintenance.md): consolidation, note maintenance, preview, backup and recovery.
- [Evidence CLI](docs/zotero-ai-evidence.md): draft redaction, manifest hashing, reviewed archiving and file verification.

## Security model

- Read-only by default; no automatic mutations or permanent record deletion.
- Every maintenance write requires explicit confirmation and current authorization.
- TLS verification remains enabled for Java and Python.
- API keys, private files and service tokens belong in a private environment or secret store, not the repository.
- Keep service state directories private; use a dedicated unprivileged account and mode `0600` for service-owned environment files.
- Diagnostic logs contain bounded phase, code and trace identifiers rather than raw worker stderr, credentials or research content.
- A single server exposes one configured permission scope. Use separate instances for different upstream access requirements.

## Validation

**The stable MCP backend is v0.1.0; live verification is complete.** [Release](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.0)

The following live checks were completed on 29 November 2026 against the deployment of [`4e9d2ee`](https://github.com/Voryalis/mnemosyne/commit/4e9d2eeceba59ddf93c9e62509dbe7fc1fe88c64).

| Check | Result |
| --- | --- |
| Java 21, Python 3.10 and Python 3.14 CI | [Passed](https://github.com/Voryalis/mnemosyne/actions/runs/46273519145) |
| Library discovery and permissions | Passed across five configured libraries |
| SOCKS5 child-note cleanup previews | Passed across all five |
| Backup listing | Passed across all five |
| Bibliographic duplicate detection | Passed across all five |
| Duplicate consolidation preview | Passed; not applied |
| Structured diagnostic errors | Verified with a rejected parent selection |
| Live evidence archiving and backup recovery | Passed on 30 November 2026 in an isolated disposable group |
| First versioned release | [Published v0.1.0](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.0) |

No Zotero records were modified during the 29 November deployment checks.

### Release verification — 30 November 2026

The release candidate at [`081c461`](https://github.com/Voryalis/mnemosyne/commit/081c461bfce8ae8d6d40a69da9eae777d0ed9bbc) passed [CI](https://github.com/Voryalis/mnemosyne/actions/runs/46354524785) (29 Java tests and 54 Python tests). All 13 live MCP verification steps passed in a dedicated private test group using synthetic records and a restricted key. The operator also confirmed manual attachment and index verification.

- Invalid confirmation rejected before backup creation.
- Evidence archive and independent SHA-256 verification succeeded; repeated application reused the attachment and index keys.
- Exact duplicate child-note cleanup, backup inspection, guarded restoration and repeated recovery preview succeeded.
- Initially nonidentical test notes were corrected before cleanup; no code change was needed.

These results cover the tested workflows, not every possible production library state. See the [verification procedure](docs/release-verification.md).

## Troubleshooting

| Symptom | Action |
| --- | --- |
| Zotero 401 / 403 | Check key, library membership, permissions and group editing policy |
| Missing file or full text | Confirm file synchronization and index availability |
| SOCKS dependency error | Check the actual service interpreter using `python3 -I -c 'import socks'` |
| TLS error | Check the proxy endpoint and Java/Python CA trust |
| Old maintenance error after updating | Verify deployed JAR and worker paths, then restart |
| Maintenance request rejected | Inspect phase, code and trace ID; validate library alias and parent selection |
| HTTP 401 / 403 / 421 | Check upstream token, Host and gateway Origin handling |
| Backoff requested | Honor Zotero retry guidance |
| Empty PDF text | Check whether the page is scanned or image-only |

Successful maintenance responses include `diagnosticsVersion` for protocol compatibility. For detailed diagnostics and Fish redeployment instructions, see [Troubleshooting maintenance](docs/deployment.md#troubleshooting-maintenance).

## Scope

Text extraction covers text-bearing PDF pages, DOCX body paragraphs and tables, displayed XLSX cell values, and UTF-8 text formats. OCR, encrypted files, images, embedded objects, Word headers and footnotes are not supported. Attachment reads download and parse the file again, with a 25 MiB attachment limit and a 5 million UTF-16-unit offset ceiling. Linked local files and personal WebDAV storage are outside the Web API file flow. Duplicate candidates do not cross scan windows or libraries. Proxy endpoint authentication and native OAuth are outside the server's scope.

## Native desktop preview

The [v0.1.2 Linux desktop preview](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.2) adds guided setup, automatic selection of a sole readable library and visible group IDs for libraries with matching names. Search results have page controls at both ends. **Back** returns from a reference to the results. [Compare the two versions](docs/desktop-ui-review.md).

The desktop runs a local read-only Java session. Browse collections, search references, read notes and inspect duplicate candidates. Choose Nivoryth, Aqua Graphite or Obsidian Graphite. Existing MCP deployments and the Java v0.1.0 backend stay unchanged.

### Development build

The [desktop work in progress](https://github.com/Voryalis/mnemosyne/issues/16) connects once on launch when a profile already has an approved JAR and saved library routes. To opt out, choose **Settings → Use manual start → Save settings**. **Library audit** flags missing titles, authors and dates in pages of 20. **Evidence archives** compares a standalone Zotero file with a trusted SHA-256. For a reviewed archive, set an existing private maintenance directory in Settings and reconnect. The bundled Python worker can preview a staged manifest, verify its files and compliance index, and inspect backups for the selected library. The desktop cannot apply plans or restore backups.

The development build can also start an existing [ChatGPT tunnel](docs/desktop-architecture.md#chatgpt-tunnel-on-linux). Enable it once in **Connections** after connecting to Zotero. The Linux preview in a successful desktop pull request run includes `launch.sh --install` to add an application menu shortcut. Keep the extracted folder in place.

### Try the Linux desktop preview

Download the Linux x86_64 archive and checksum from the [release page](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.2). The desktop requires glibc 2.39 or newer and native display libraries. The backend requires Java 21. Run these commands from the directory containing both files.

```sh
sha256sum -c mnemosyne-0.1.2-linux-x86_64.tar.gz.sha256 &&
tar -xzf mnemosyne-0.1.2-linux-x86_64.tar.gz &&
cd mnemosyne-0.1.2-linux-x86_64 &&
./launch.sh --display-backend wayland
```

For XWayland or X11 use `./launch.sh --display-backend x11`. Follow the included `INSTALL.md` to approve the bundled backend and configure a read-scoped Zotero key. Upgrading from v0.1.1 preserves saved paths. If you previously relied on the working directory alone, review the new JAR in Setup and save its path once.

The supported build uses full redraw on Tiny Skia. The [PR #11 test build](https://github.com/Voryalis/mnemosyne/pull/11) met the idle memory and CPU targets on Hyprland. Physical display FPS and fully cold startup remain unmeasured. Windows, macOS, Linux ARM64 and older Linux distributions remain unverified.

- [Release notes and upgrades](docs/release-notes-v0.1.2.md)
- [Build and launch on CachyOS](docs/desktop-development.md)
- [Desktop architecture and credential handling](docs/desktop-architecture.md)
- [Design system and three theme screenshots](docs/design-system.md)
- [Desktop UI specification](docs/desktop-ui-specification.md)
- [Performance](docs/performance.md) and [roadmap](ROADMAP.md)

## Development

```sh
mvn clean verify
python3 -m pip install -r requirements-socks.txt
python3 -B -m unittest discover -s tests
```

Run the Python commands in a virtual environment. OpenSSL is required for the local SOCKS/TLS integration fixtures. Tests use synthetic data, mocked Zotero responses and loopback fixtures.

| Documentation | Focus |
| --- | --- |
| [Architecture](docs/architecture.md) | Components and dependencies |
| [Deployment](docs/deployment.md) | Service configuration, proxy setup, diagnostics |
| [Zotero maintenance](docs/zotero-maintenance.md) | Review, consolidation and recovery |
| [AI-use evidence](docs/zotero-ai-evidence.md) | Evidence preparation, archiving and verification |
| [Release verification](docs/release-verification.md) | Automated coverage and live disposable-group procedure |

## License

[MIT](LICENSE).

<div align="center">

*Research infrastructure built around the sources, not around the conversation.*

</div>
