# Mnemosyne MCP server

[Desktop preview](../README.md#native-desktop-preview) · [Research tools](#research-interface) · [Maintenance](#library-maintenance) · [Troubleshooting](#troubleshooting)

Mnemosyne uses the Zotero Web API v3 to query personal and group libraries. The Java server handles research requests. An optional Python worker handles maintenance plans, backups and recovery.

## Quick start

Install JDK 21, Maven 3.9 or later and Git. Maintenance also requires Python 3.10 or later on a POSIX host.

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
| `ZOTERO_API_KEY` | Use a read-scoped key. Public reads with explicit IDs can omit it |
| `ZOTERO_USER_ID` | Numeric user ID or `auto` |
| `ZOTERO_GROUP_IDS` | Comma-separated group IDs or `auto` |
| `MNEMOSYNE_PROXY` | Leave unset for direct HTTPS, or set `http://host:port`, `socks5h://host:port` or `socks5://host:port` |
| `MNEMOSYNE_PORT` | Streamable HTTP port, default `8080` |
| `MNEMOSYNE_HTTP_TOKEN` | HTTP requires a bearer token of 32–256 URL-safe characters |

Automatic discovery refreshes approximately every five minutes. Call `refresh_libraries` to refresh immediately. Explicit numeric IDs provide fixed routes. You can combine them with automatic discovery. If discovery fails, discovered permissions are cleared and explicit routes remain available subject to Zotero authorization.

### Connect ChatGPT

For private libraries, use an authorized tunnel or an authenticated HTTPS gateway with OAuth. A local stdio process requires a client to launch it.

For an HTTP gateway, follow these steps.

1. Generate a separate upstream service token using `openssl rand -hex 32`.
2. Configure `MNEMOSYNE_HTTP_TOKEN` and launch `java -jar target/mnemosyne.jar http`. The server binds to `127.0.0.1:8080/mcp`.
3. Configure HTTPS, OAuth discovery and intended-user authorization at the gateway.
4. In an eligible ChatGPT workspace, configure the custom MCP app and complete authentication.
5. Verify discovery, search and retrieval using a test library before exposing private records.

See the [deployment guide](deployment.md) and [OpenAI connection guide](https://developers.openai.com/apps-sdk/deploy/connect-chatgpt/). Workspace policies determine availability. Selected source content is sent to the connected assistant as tool results.

For an existing stdio tunnel, see [Check a tunnel connection](deployment.md#check-a-tunnel-connection).

## Research interface

The configured server offers 20 research and inspection tools and eight maintenance and recovery tools.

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

### Example requests

> Search Zotero for collective memory. Read the first two physical PDF pages of the selected paper and include the source metadata.

> Find duplicate references in the selected group. Stop after the consolidation preview.

### Retrieval conventions

- Use `personal` or `group:<id>` to select a library. Without an alias, research tools use the personal library or the sole available library. Maintenance always requires a library alias.
- Continue a list by passing `nextStart` as `start` until it is null. Lists default to 20 items and allow up to 100. BibTeX allows 50. Duplicate detection scans 200 references by default and allows up to 500.
- Continue text with `nextOffset`. Chunks default to 6,000 UTF-16 units and allow up to 16,000. PDF page numbers start at 1 and refer to physical pages. Check printed numbering separately.
- Decode each Base64 chunk separately and concatenate the bytes in offset order. Pass the first SHA-256 digest as `expectedSha256` for subsequent chunks. Compare the reconstructed file hash with a trusted digest.

## Scope

Text extraction covers text-bearing PDF pages, DOCX body paragraphs and tables, displayed XLSX cell values, and UTF-8 text formats. OCR, encrypted files, images, embedded objects, Word headers and footnotes are not supported. Attachment reads download and parse the file again, with a 25 MiB attachment limit and a 5 million UTF-16-unit offset ceiling. Linked local files and personal WebDAV storage are outside the Web API file flow. Duplicate candidates do not cross scan windows or libraries. Proxy endpoint authentication and native OAuth are outside the server's scope.

## Library maintenance

Select a library and preview the plan. Review the affected keys and any conflicts before authorizing a write. After applying a plan, verify the result and retain its backup for recovery.

### Enable the worker

| Variable | Purpose |
| --- | --- |
| `MNEMOSYNE_MAINTENANCE_SCRIPT` | Absolute path to trusted `scripts/zotero_mcp.py` |
| `MNEMOSYNE_MAINTENANCE_DIR` | Private service-owned state directory, mode `0700` |
| `MNEMOSYNE_ACCESS_MODE` | `read-only` by default, `read-write` for approved mutations |
| `MNEMOSYNE_WRITE_LIBRARIES` | Explicit alias allowlist or `auto` for authorized discovered libraries |

Keep the worker modules beside the entry point. Choose a fixed allowlist if future groups should require explicit approval. The Java server checks current Zotero permissions, group role and editing policy before it calls the worker.

### SOCKS5 setup

Follow the [worker installation steps](deployment.md#deploying-the-maintenance-worker-with-socks5) to install PySocks into the service interpreter. Direct and HTTP CONNECT deployments need no additional Python package. Deploy the JAR and worker scripts from the same checkout.

### Maintenance tools

| Tool | Operation |
| --- | --- |
| `plan_duplicate_consolidation` | Preview consolidation while retaining the first key |
| `plan_child_note_cleanup` | Preview duplicate child notes, optionally by top-level parent |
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

Use the [maintenance CLI](zotero-maintenance.md) for standalone consolidation or recovery. The [evidence CLI](zotero-ai-evidence.md) supports redaction, manifest hashing and file verification.

## Security model

- Keep credentials in the service environment or a secret store. Use a dedicated account and restrict service environment files to mode `0600`.
- Use separate instances for different access scopes. Keep TLS certificate and hostname checks enabled.
- Worker diagnostics identify the phase, error code and trace ID. Keep raw worker output, research content and credentials private.
- A search never mutates Zotero. The server requires explicit confirmation for every maintenance write and does not permanently delete records.

## Troubleshooting

| Symptom | Action |
| --- | --- |
| Zotero 401 / 403 | Check key, library membership, permissions and group editing policy |
| Missing file or full text | Confirm file synchronization and index availability |
| SOCKS dependency error | Check the actual service interpreter using `python3 -I -c 'import socks'` |
| TLS error | Check the proxy endpoint and Java/Python CA trust |
| Old maintenance error after updating | Verify deployed JAR and worker paths, then restart |
| Maintenance request rejected | Check the phase, code, trace ID, library alias and parent selection |
| HTTP 401 / 403 / 421 | Check upstream token, Host and gateway Origin handling |
| Backoff requested | Honor Zotero retry guidance |
| Empty PDF text | Check whether the page is scanned or image-only |

If local readiness succeeds and remote requests time out, [check the tunnel](deployment.md#check-a-tunnel-connection). For worker diagnostics and Fish redeployment steps, see [Troubleshooting maintenance](deployment.md#troubleshooting-maintenance). Successful maintenance responses include `diagnosticsVersion`.

## Development

```sh
mvn clean verify
python3 -m pip install -r requirements-socks.txt
python3 -B -m unittest discover -s tests
```

Run the Python commands in a virtual environment. OpenSSL is required for the local SOCKS/TLS integration fixtures. Tests use synthetic data, mocked Zotero responses and loopback fixtures.
