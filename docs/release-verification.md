# v0.1.0 release verification

## Automated coverage

The existing standalone evidence tests cover manifest hashes, changed inputs, upload readback, lost registration acknowledgement, idempotency and verification without writes. Existing worker tests use mocked API methods to cover cleanup backups, protected records, partial merge recovery and versioned restoration. Java tests exercise live-permission decisions against fixtures and check the worker request and diagnostics contracts.

The release-readiness tests drive the Python worker's JSON entry point with synthetic Zotero API and storage responses and a fresh private state directory. They exercise interrupted evidence uploads, fresh-plan retries, independent byte verification, idempotency, a partial cleanup after an HTTP 403, exact confirmations, stale recovery versions and guarded restoration. These tests simulate upstream behavior. See the [release results](#release-results) for the separate live run.

## Prepare a disposable Zotero group

1. Create a new **private** Zotero group for this run. Enable item and file editing for your test account. Create a fresh API key with read and write access to this group only. Disable personal access and grants for other groups.
2. In the new group, create a top-level collection named **AI-use logs**. Outside that collection, create a book titled **MNEMOSYNE synthetic release fixture** with two child notes containing identical text and no tags, links or relations. Sync to Zotero Web and record the numeric group ID, root collection key and parent item key.
3. Run the following in Fish from a checkout of the PR branch. The command opens a local MCP session over stdio. The server inherits the group-scoped key from the Fish function. Enter one JSON tool call per line and press Ctrl+D to end the session.

```fish
function mnemosyne_release_verification
    set -lx ZOTERO_USER_ID ''
    set -lx MNEMOSYNE_PROXY ''
    set -lx MNEMOSYNE_ACCESS_MODE read-write
    set -l group_id
    read --prompt-str 'Disposable group numeric ID: ' group_id; or return 1
    string match -qr '^[1-9][0-9]{0,19}$' -- "$group_id"; or return 1
    set -lx ZOTERO_GROUP_IDS "$group_id"
    set -lx MNEMOSYNE_WRITE_LIBRARIES "group:$group_id"
    set -lx ZOTERO_API_KEY
    read --silent --prompt-str 'Disposable-group Zotero key: ' ZOTERO_API_KEY; or return 1
    printf '\n'
    test -n "$ZOTERO_API_KEY"; or return 1
    set -l repo (pwd -P); or return 1
    set -lx MNEMOSYNE_MAINTENANCE_SCRIPT "$repo/scripts/zotero_mcp.py"
    set -lx MNEMOSYNE_MAINTENANCE_DIR (mktemp -d); or return 1
    set -l manifest_id (openssl rand -hex 16); or return 1
    set -l stage "$MNEMOSYNE_MAINTENANCE_DIR/evidence/$manifest_id"
    mkdir -m 700 "$MNEMOSYNE_MAINTENANCE_DIR/evidence" "$stage"; or return 1
    printf 'Synthetic MNEMOSYNE release fixture.\n' > "$stage/reviewed.txt"; or return 1
    chmod 600 "$stage/reviewed.txt"; or return 1
    python3 "$repo/scripts/zotero_ai_evidence.py" manifest "$stage/manifest.json" \
        --entry maintenance "$stage/reviewed.txt" 'Synthetic release fixture' 'Disposable group verification'; or return 1
    sha256sum "$stage/reviewed.txt"; or return 1
    mvn --batch-mode --no-transfer-progress clean verify; or return 1
    printf 'Group alias %s\nManifest ID %s\nPrivate state %s\n' \
        "$MNEMOSYNE_WRITE_LIBRARIES" "$manifest_id" "$MNEMOSYNE_MAINTENANCE_DIR"
    python3 -c '
import json
import subprocess
import sys

process = subprocess.Popen(
    ["java", "-jar", sys.argv[1], "stdio"],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
)

def send(message):
    process.stdin.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    process.stdin.flush()

def request(number, method, params):
    send({"id": number, "method": method, "params": params})
    for line in process.stdout:
        reply = json.loads(line)
        if reply.get("id") == number:
            return reply
    raise SystemExit("MCP server exited before replying")

try:
    reply = request(0, "initialize", {
        "protocolVersion": "2025-03-26", "capabilities": {},
        "clientInfo": {"name": "release-verification", "version": "1"},
    })
    if "result" not in reply:
        raise SystemExit(json.dumps(reply))
    send({"method": "notifications/initialized"})
    print("Enter one JSON object with name and arguments per line. Press Ctrl+D to exit.")
    for number, line in enumerate(sys.stdin, 1):
        try:
            call = json.loads(line)
            params = {"name": call["name"], "arguments": call.get("arguments", {})}
        except (ValueError, KeyError, TypeError, AttributeError):
            print("Expected a JSON object with name and arguments.")
            continue
        reply = request(number, "tools/call", params)
        print(json.dumps(reply.get("result", reply), indent=2))
finally:
    process.stdin.close()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
' "$repo/target/mnemosyne.jar"
end
mnemosyne_release_verification
functions --erase mnemosyne_release_verification
```

The setup uses direct HTTPS. To repeat through SOCKS5, install the optional dependency in the worker interpreter and replace the empty `MNEMOSYNE_PROXY` assignment with your SOCKS5 endpoint before running the function. [SOCKS5 setup](mcp.md#socks5-setup)

## Exercise MCP against the test group

Submit each tool and its arguments using this JSON shape. Substitute values for angle-bracket placeholders without retaining the brackets. Copy each confirmation exactly from its corresponding preview while the plan is still valid. Read the returned structured content or error for each call.

```json
{"name":"refresh_libraries","arguments":{}}
{"name":"list_backups","arguments":{"library":"group:<id>"}}
```

| Step | Tool and arguments | Expected result |
| --- | --- | --- |
| 1 | `refresh_libraries` with `{}` | Only the intended group is listed, with write permission. Stop if any other library appears or the group is unwritable. |
| 2 | `list_backups` with `{"library":"group:<id>"}` | `total` is zero. |
| 3 | `plan_evidence_archive` with `{"library":"group:<id>","manifestId":"<manifest-id>","root":"<root-key>"}` | Correct group ID, reviewed file and digest in the preview. Verify the manifest hash against the terminal hash and copy the plan ID and confirmation. |
| 4 | `apply_maintenance_plan` with `{"library":"group:<id>","planId":"<evidence-plan>","confirmation":"invalid"}` | Rejected. Backup count stays zero and group records stay unchanged. |
| 5 | Same apply with the exact evidence confirmation | `status: verified`, a backup ID, one attachment key and an index key. |
| 6 | `verify_evidence_archive` with the inputs from step 3 | Same attachment and index keys. Compare the returned attachment SHA-256 to the terminal hash. Download the attachment through Zotero Web and run `sha256sum "$HOME/Downloads/ACTUAL_FILENAME"` with the actual filename. Open the index and check its link. |
| 7 | Repeat step 3 and apply the new plan with its own confirmation | Same attachment and index keys, with one attachment and one index in Zotero Web. A freshly confirmed plan creates its own local backup entry. |
| 8 | `plan_child_note_cleanup` with `{"library":"group:<id>","parents":["<parent-key>"]}` | Exactly one redundant note under the synthetic parent. Stop if any additional record is proposed. |
| 9 | `apply_maintenance_plan` with the cleanup plan ID and its exact confirmation | One note moves to Trash. The retained copy remains under the parent. |
| 10 | `list_backups` with the group alias, then `inspect_backup` with `{"library":"group:<id>","backupId":"<cleanup-backup>"}` | The cleanup backup appears with kind `notes` and the expected parent and note keys. Evidence backups describe the plan. Automatic Zotero restoration applies to supported maintenance backups such as the note cleanup. |
| 11 | `plan_backup_recovery` with the same group and cleanup backup ID | Exactly the trashed note is listed, with the `deleted` field. |
| 12 | `apply_maintenance_plan` with the recovery plan ID and its exact confirmation | `status: verified`, a recovery backup ID and exactly the note key under `restored`. Zotero Web shows both notes under the parent. |
| 13 | Repeat step 11 | Empty `restore` list and null `planId`. |

To verify a live version conflict, after step 11 edit the synthetic trashed note only if your Zotero client supports it. Alternatively restore the synthetic note manually in Zotero and sync. Apply the stale recovery plan and expect rejection before an additional backup or write. If you used manual restoration, repeat steps 8–13 with fresh plans and backup IDs to complete the guarded restoration check. The simulated suite covers HTTP 403 and interruption deterministically.

Record the checkout commit, date, pass/fail for each row, Zotero item and backup counts, and redacted diagnostic codes. Exit the session, revoke the disposable API key and retain the private state only as long as needed for review. If an operation stops after creating a backup, inspect it and compare actual group state before proceeding. For an interrupted evidence upload, stage the same reviewed manifest and get a fresh plan. For interrupted cleanup, preview recovery from the original cleanup backup first.

## Release results

The following live checks were completed on 29 November 2026 against the deployment of [`4e9d2ee`](https://github.com/Voryalis/mnemosyne/commit/4e9d2eeceba59ddf93c9e62509dbe7fc1fe88c64).

| Check | Result |
| --- | --- |
| Java 21, Python 3.10 and Python 3.14 CI | [Passed](https://github.com/Voryalis/mnemosyne/actions/runs/46273519145) |
| Library discovery and permissions | Passed across five configured libraries |
| SOCKS5 child-note cleanup previews | Passed across all five |
| Backup listing | Passed across all five |
| Bibliographic duplicate detection | Passed across all five |
| Duplicate consolidation preview | Preview passed without applying changes |
| Structured diagnostic errors | Verified with a rejected parent selection |
| Live evidence archiving and backup recovery | Passed on 30 November 2026 in an isolated disposable group |
| First versioned release | [Published v0.1.0](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.0) |

No Zotero records were modified during the 29 November deployment checks.

### Release verification — 30 November 2026

The release candidate at [`081c461`](https://github.com/Voryalis/mnemosyne/commit/081c461bfce8ae8d6d40a69da9eae777d0ed9bbc) passed [CI](https://github.com/Voryalis/mnemosyne/actions/runs/46354524785) (29 Java tests and 54 Python tests). All 13 live MCP verification steps passed in a dedicated private test group using synthetic records and a restricted key. The operator also confirmed manual attachment and index verification.

- Invalid confirmation rejected before backup creation.
- Evidence archive and independent SHA-256 verification succeeded. Repeated application reused the attachment and index keys.
- Exact duplicate child-note cleanup, backup inspection, guarded restoration and repeated recovery preview succeeded.
- Initially nonidentical test notes were corrected before cleanup. The code stayed unchanged.

These results describe the v0.1.0 release checks. Repeat the disposable-group procedure to verify a new deployment.
