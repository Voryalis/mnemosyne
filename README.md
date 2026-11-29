<div align="center">

# MNEMOSYNE

*Μνημοσύνη · Memory*

**Research memory infrastructure for AI assistants**

Search · Read · Cite · Maintain · Verify

[![Java 21](https://img.shields.io/badge/Java-21-263550)](https://adoptium.net/temurin/releases/?version=21)
[![Maven verification](https://github.com/Voryalis/mnemosyne/actions/workflows/maven.yml/badge.svg)](https://github.com/Voryalis/mnemosyne/actions/workflows/maven.yml)
[![MIT](https://img.shields.io/badge/License-MIT-82633c)](LICENSE)

[Overview](#overview) · [Quick start](#installation) · [Tools](#research-tools) · [ChatGPT](#chatgpt) · [Maintenance](#mcp-library-management) · [Architecture](docs/architecture.md)

</div>

## Overview

In Greek mythology, Mnemosyne personifies memory. This project brings a researcher's accumulated reading into an AI session. Search Zotero for a reference, open an attached paper or note, then cite the original source using its bibliographic record and a page or cell locator.

MNEMOSYNE is a Java MCP server with read-only access by default for personal and group Zotero libraries, including private groups authorized by your Zotero API key. It uses the Zotero Web API v3 and supports local stdio and authenticated Streamable HTTP.

### Capabilities

| Research workflow | Supported functionality |
| --- | --- |
| Discover | Personal and group libraries, automatic discovery, permission inspection |
| Retrieve | Bibliographic metadata, full-text search, notes and document extraction |
| Cite | Source metadata, BibTeX, physical PDF pages and spreadsheet cell locators |
| Verify | Chunked attachment retrieval and independent SHA-256 verification |
| Maintain | Duplicate consolidation, exact child-note cleanup, reviewed plans and backups |
| Preserve | Reviewed AI-use evidence archives, integrity verification and guarded recovery |

### Architecture

```mermaid
flowchart LR
    A[AI assistant] -->|MCP| B[Mnemosyne Java server]
    B -->|Zotero Web API v3| C[Personal and group libraries]
    B -->|Reviewed maintenance plans| D[Python maintenance worker]
    D -->|Authorized operations| C
    D --> E[Private plans and backups]
```

Local clients use stdio; remote clients use authenticated Streamable HTTP behind an OAuth-capable gateway. Read-only access is the default. Write operations require explicit authorization, reviewed plans and confirmation.

## Installation

Install a **Java 21 JDK**, **Maven 3.9+**, and Git. Build from source.

```sh
git clone https://github.com/Voryalis/mnemosyne.git
cd mnemosyne
mvn clean verify
```

The executable is `target/mnemosyne.jar`.

Create a [Zotero API key](https://www.zotero.org/settings/keys) with read access to the libraries you intend to expose. Enable group-library access for the selected private groups and leave write permissions disabled. Use the numeric user ID shown on the Zotero key settings page and the numeric IDs from group library URLs. Libraries must be synced to Zotero's servers.

### Linux and Fish

In Bash, prompt for the key in a private terminal and substitute your library IDs.

```bash
read -rsp 'Zotero API key: ' ZOTERO_API_KEY
printf '\n'
export ZOTERO_API_KEY
export ZOTERO_USER_ID='<numeric-user-id>'
# Optional: export ZOTERO_GROUP_IDS='<group-id>,<group-id>'
java -jar target/mnemosyne.jar stdio
```

In Fish, use a session-scoped exported variable and a silent prompt.

```fish
read --silent --export --prompt-str 'Zotero API key: ' ZOTERO_API_KEY
set -gx ZOTERO_USER_ID '<numeric-user-id>'
# Optional: set -gx ZOTERO_GROUP_IDS '<group-id>,<group-id>'
java -jar target/mnemosyne.jar stdio
```

A running stdio server waits for MCP messages. In an MCP client, configure the command to launch it with an absolute JAR path. Launch the client with the exported environment, or use the client's secret or environment configuration.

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

| Environment variable | Purpose |
| --- | --- |
| `ZOTERO_API_KEY` | Zotero key. Use read access by default and grant write access only for explicitly authorized libraries. May be omitted for public reads. |
| `ZOTERO_USER_ID` | Numeric personal library ID, or `auto` to identify the authenticated user. |
| `ZOTERO_GROUP_IDS` | Comma-separated numeric group IDs, or `auto` to discover the authenticated user’s accessible groups. Configure a personal library, group libraries, or both. |
| `MNEMOSYNE_PROXY` | Empty for direct connections. Use `http://proxy.example:3128` for HTTP CONNECT, or `socks5h://127.0.0.1:1080` for SOCKS5 with proxy-side destination DNS. `socks5://` is an alias with the same DNS behavior. |
| `MNEMOSYNE_PORT` | Local Streamable HTTP port. Defaults to `8080`. |
| `MNEMOSYNE_HTTP_TOKEN` | Required for HTTP. Use a separate random bearer token of 32–256 URL-safe characters. |

For a Linux service, use a dedicated unprivileged account and supply the environment through a secret manager or a service-owned environment file outside the checkout with mode `0600`. Use the launcher or service account's private environment for local clients. Keep private attachments, API keys, and authentication headers out of Git, trace logs, and tool arguments.

## Research tools

The MCP interface exposes 28 tools: 20 research and inspection tools and 8 maintenance and recovery tools listed in the respective sections below.

| Tool | What it returns |
| --- | --- |
| `list_libraries`, `refresh_libraries` | Library aliases, names, IDs, types, and effective read/write permissions. Refresh queries Zotero immediately. |
| `search`, `fetch` | Title, creator and year search with stable result IDs, followed by citation-ready Zotero metadata |
| `list_references`, `list_collections`, `get_reference` | Reference pages, collection hierarchy keys, and complete Zotero item records |
| `list_items` | All item types at library or collection scope, optionally filtered by Zotero item type |
| `list_attachments`, `read_attachment` | Standalone or child attachments and text chunks from PDF, DOCX, XLSX, TXT, Markdown, JSON, CSV, or BibTeX |
| `download_attachment`, `verify_attachment` | Base64 file chunks and a separate download that compares SHA-256 with a trusted digest |
| `list_notes`, `list_standalone_notes`, `read_note` | Standalone and child notes with plain text and source metadata |
| `search_full_text`, `read_indexed_text` | Zotero's everything search and synced indexed text with coverage fields |
| `detect_duplicates` | Candidate groups by DOI, URL, or normalized title within the scan window |
| `export_bibtex` | Zotero-generated BibTeX for an item or a page of references |
| `get_source` | Zotero item links and the parent reference's complete bibliographic fields |

Library aliases are `personal` and `group:<id>`. Read calls default to the available personal library or the only available group. Supply `library` explicitly when working across groups. For list tools, pass the returned `nextStart` as `start`. A null cursor ends the list. The default page size is 20, with a maximum of 100 (50 for BibTeX export). Duplicate detection defaults to a scan of 200 references and accepts up to 500 at a time.

Text tools accept an `offset` and `chars` (default 6,000, maximum 16,000). Continue with `nextOffset`. PDF offsets are relative to the 1-based physical `page`; use `nextPage` with an offset of zero when a page ends. For printed citations, verify the paper's printed pagination against its physical PDF pages. XLSX output identifies sheets and cell coordinates.

For a binary download, concatenate the independently Base64-decoded chunks in `offset` order. Pass `nextOffset` and the first chunk's `sha256` as `expectedSha256` on each continuation. Pass a digest from a reviewed manifest or another trusted source to `verify_attachment` to compare it with a fresh download. Hash the reassembled file locally to check the reconstructed bytes.

An example prompt after connecting the server:

> Search Zotero for “collective memory.” For the most relevant paper, retrieve the DOI and authors, then read the first two PDF pages. Cite the paper using its Zotero metadata and specify the physical PDF page for each quotation.

## ChatGPT

A local MCP client can connect directly. **ChatGPT needs a reachable HTTPS MCP URL and OAuth for a private library.** Deploy the server behind an authenticated OAuth-capable MCP gateway before connecting it. The local bearer token is an upstream service credential kept by the gateway.

1. Generate the upstream token with `openssl rand -hex 32`, put it in the service environment as `MNEMOSYNE_HTTP_TOKEN`, and run `java -jar target/mnemosyne.jar http`. The service listens at `http://127.0.0.1:8080/mcp` and rejects requests without the bearer token.
2. Follow the [deployment guide](docs/deployment.md) to expose `https://your-host.example/mcp` with TLS, OAuth discovery, and authorization for the intended ChatGPT users. Start with a public or test library when validating the gateway.
3. In an eligible ChatGPT workspace, enable Developer Mode, create a custom app with the HTTPS MCP URL, select OAuth, and complete authorization. A workspace administrator may need to enable custom apps. Test `list_libraries`, `search`, and `fetch` before opening private content. [OpenAI connection guide](https://developers.openai.com/apps-sdk/deploy/connect-chatgpt/)
4. Use the app in a conversation. Selected metadata, notes, and document chunks will be sent to ChatGPT as tool results. Give each deployment only the Zotero permissions its authorized users should share.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Zotero returns 401 or 403 | Check the Zotero key, numeric library ID, private group membership, and key permissions for that group. |
| Zotero returns 404 for a file or full text | Verify that the attachment was synced to Zotero and that an index exists. Linked local files and personal WebDAV storage are outside the Web API file flow. |
| Search misses text visible in Zotero | Check index synchronization and try a shorter search phrase. Zotero's `everything` mode also matches metadata. |
| HTTP endpoint returns 401, 403, or 421 | Confirm the service bearer token, the loopback upstream Host, and absence of browser Origin headers on the gateway-to-server request. |
| ChatGPT cannot discover or authenticate the app | Confirm publicly reachable HTTPS, the OAuth discovery challenge, token audience, redirect registration and workspace settings. |
| Proxy or TLS fails | Check the proxy scheme and endpoint. Install the applicable root CA for Java and Python. The Python worker supports `SSL_CERT_FILE` or `SSL_CERT_DIR` in the service environment. |
| Empty PDF page | The page may contain only images. Use an OCRed copy in Zotero, or query the synced index if present. |
| Zotero asks you to back off | Retry later. The process honors Zotero's `Backoff` and `Retry-After` headers. |

## Automatic library discovery

With a Zotero API key in the service environment, set either or both discovery options.

```sh
export ZOTERO_USER_ID=auto
export ZOTERO_GROUP_IDS=auto
```

MNEMOSYNE identifies the key owner and pages through that user’s accessible Zotero groups. It refreshes the list about every five minutes while running, so newly accessible groups appear without changing the configuration. Call `refresh_libraries` to check immediately. Use numeric IDs to keep a fixed set of library routes. Automatic group discovery can be combined with a fixed personal ID, and vice versa.

`list_libraries` retains the alias arrays `libraries` and `writeLibraries`. Each entry in `libraryDetails` reports its alias, name, ID, type, and effective `read` and `write` flags. Group metadata can be visible even when Zotero restricts reading its items. A discovery failure reports `discoveryStatus: "unavailable"`, clears discovered permissions, and preserves explicit library routes for Zotero to handle directly.

## MCP library management

The maintenance tools appear in MCP discovery in both access modes. Configure Python 3.10+ on a POSIX host and set these variables to enable maintenance previews, backup inspection, and evidence verification. The worker supports direct HTTPS, HTTP CONNECT, and SOCKS5. Both `socks5://` and `socks5h://` resolve Zotero and storage hostnames through the proxy. SOCKS maintenance requires PySocks in the Python installation used by the service. Direct and HTTP proxy connections require only the Python standard library.

For a SOCKS deployment, install the optional dependency in a virtual environment and put its `bin` directory first on the service's `PATH`.

```sh
python3 -m venv /path/to/mnemosyne-venv
/path/to/mnemosyne-venv/bin/python -m pip install -r requirements-socks.txt
/path/to/mnemosyne-venv/bin/python3 -I -c 'import socks'
```

The same `MNEMOSYNE_PROXY` setting works for the standalone Python CLIs when run with that interpreter. See the [deployment guide](docs/deployment.md#deploying-the-maintenance-worker-with-socks5) for restart and verification steps.

| Environment variable | Purpose |
| --- | --- |
| `MNEMOSYNE_ACCESS_MODE` | `read-only` by default. Set `read-write` to permit confirmed Zotero mutations. |
| `MNEMOSYNE_WRITE_LIBRARIES` | Comma-separated allowlist such as `personal,group:42`, or `auto` to authorize every exposed library for which Zotero permits writes. Required in write mode. |
| `MNEMOSYNE_MAINTENANCE_SCRIPT` | Absolute path to `scripts/zotero_mcp.py` in a trusted checkout. Keep the Python CLI modules beside it. |
| `MNEMOSYNE_MAINTENANCE_DIR` | Absolute path to a private service-owned directory (mode `0700`) for plans, backups, and staged evidence. |

To opt in to dynamically authorizing writes, set both variables and configure the maintenance worker.

```sh
export MNEMOSYNE_ACCESS_MODE=read-write
export MNEMOSYNE_WRITE_LIBRARIES=auto
```

Dynamic authorization includes libraries discovered in the future. Use an explicit alias allowlist to keep the write scope fixed while discovering additional libraries for reading. Before each maintenance call, MNEMOSYNE rechecks the key and the selected library’s current permissions, including for local backup and manifest access. For groups, it also checks the authenticated user’s role and the group’s editing policy.

Every maintenance call requires an explicit `library` alias. A write requires the server's write mode, an authorized alias, Zotero key permissions for that library, and the exact confirmation phrase from the preview. Review the keys and changes, then have the user explicitly approve the phrase before calling `apply_maintenance_plan`. Plans expire after 30 minutes and can only start applying once. The server saves a private backup before the first write. A failure after that point returns the backup ID.

| Tool | Use |
| --- | --- |
| `plan_duplicate_consolidation` | Review source keys, metadata conflicts, and child moves. The first key is retained. Optional `trash: true` sends cleared duplicate parents to Zotero trash. |
| `plan_child_note_cleanup` | Find exact duplicate child notes, optionally by parent keys. Page with `nextStart` when reviewing a stable library. After applying a plan, start a fresh scan at zero, since the result set changes. |
| `plan_evidence_archive`, `verify_evidence_archive` | Preview reviewed files or verify the stored files, collections, and index against the manifest. |
| `list_backups`, `inspect_backup`, `plan_backup_recovery` | Inspect MCP maintenance backups and preview a guarded restoration of consolidation or cleanup changes. |
| `apply_maintenance_plan` | Submit the preview's `planId`, exact `confirmation`, and library alias. |

Consolidation keeps the retained record's populated fields, unions tags and collection memberships, and moves child items after checking versions. Review conflicts before approving. Cleanup excludes linked or conflicting notes and protected evidence. Evidence protection covers the AI-use logs collection hierarchy, recognized evidence markers, and compliance tags. Keep compliance records in that hierarchy or tag them `compliance`. Recovery restores known pre-write states and stops when current metadata differs from the backup. It can recover partial consolidation or cleanup, including trashed records still present in Zotero. Evidence archives can be retried using a fresh review of the same manifest. Backup recovery never removes them.

To stage evidence, create a private directory at `$MNEMOSYNE_MAINTENANCE_DIR/evidence/<manifestId>` where `manifestId` is 32 lowercase hexadecimal digits. Put reviewed UTF-8 `.txt` files beside `manifest.json`, generated with the [evidence CLI](docs/zotero-ai-evidence.md). Supply the ID and the key of the selected library's existing **AI-use logs** root collection. Only stage files the app's approved users may archive. Protect plans and backups as library data.

## Maintenance CLI

The repository also includes two Python 3.10+ command-line tools for maintaining Zotero group libraries.

- `scripts/zotero_maintenance.py` previews bibliographic consolidation, note updates, and exact duplicate child-note cleanup. Applying a maintenance plan requires explicit confirmation and a private backup. Cleanup moves eligible notes to Zotero trash and can resume from its backup. [Maintenance guide](docs/zotero-maintenance.md)
- `scripts/zotero_ai_evidence.py` prepares and redacts drafts from reviewed AI interaction records, hashes approved text into a manifest, and archives the reviewed manifest after confirmation. It checks the SHA-256 of the downloaded files. [Evidence archive guide](docs/zotero-ai-evidence.md)

Run the Python test suite with `python3 -m unittest discover -s tests`. Its Zotero requests are mocked.

Maintenance errors include a phase, a diagnostic code, and a trace ID. The Java service log records those same identifiers. A successful maintenance response includes `diagnosticsVersion`, which confirms the JAR and Python worker agree on the diagnostics protocol. Share the diagnostic fields when troubleshooting. [Maintenance diagnostics](docs/deployment.md#troubleshooting-maintenance)

## Scope and limits

- Access defaults to read-only. Approved maintenance may move items to Zotero trash. The server never permanently deletes records or automatically removes compliance evidence.
- Document extraction supports text-bearing PDF pages, DOCX body paragraphs and tables, displayed XLSX cell values, and UTF-8 text formats. OCR, encrypted Office or PDF files, embedded objects, images, Word headers and footnotes, and other attachment formats are outside the current extraction scope.
- Each attachment read downloads and parses the file again. Attachment downloads are capped at 25 MiB. Text offsets use UTF-16 units and stop at a 5 million unit offset, with a `truncated` flag if continuation is unavailable.
- Zotero controls what is synchronized and indexed. Full-text matches can include metadata and may not have a citation page. Duplicate matches are candidates and do not cross scan windows or libraries.
- One process serves one configured Zotero permission scope. Deploy separate instances where different users need different upstream library access.
- Proxy endpoint authentication and native OAuth are outside the server's scope. ChatGPT plans and workspace policies determine custom app access.

## Development

Run `mvn clean verify` on Java 21 and `python3 -B -m unittest discover -s tests`. Install `requirements-socks.txt` into the test interpreter and have OpenSSL on `PATH` to run the SOCKS and TLS integration tests. The tests use local fixtures and mocked Zotero responses. See [architecture and dependency references](docs/architecture.md). Contributions are covered by the existing [MIT license](LICENSE).
