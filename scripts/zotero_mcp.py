#!/usr/bin/env python3
"""Private JSON worker for the Java MCP server. Uses the maintenance CLI routines."""
import contextlib
import fcntl
import json
import os
import re
import secrets
import socket
import ssl
import stat
import sys
import time
from http.client import HTTPException
from pathlib import Path
from urllib.error import HTTPError, URLError

if __package__:
    from . import zotero_ai_evidence as evidence
    from . import zotero_maintenance as maintenance
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import zotero_ai_evidence as evidence
    import zotero_maintenance as maintenance

ID = re.compile(r"[0-9a-f]{32}")
MAX_SNAPSHOT_BYTES = 32 * 1024 * 1024
PLAN_LIFETIME = 30 * 60
DIAGNOSTICS_VERSION = 1


class RequestError(ValueError):
    """A fixed or validated message that is safe to send to the MCP client."""


class PhaseFailure(Exception):
    def __init__(self, phase, cause, recovery=None):
        self.phase = phase
        self.cause = cause
        self.recovery = recovery


@contextlib.contextmanager
def at_phase(phase):
    try:
        yield
    except PhaseFailure:
        raise
    except Exception as error:
        raise PhaseFailure(phase, error) from None


def diagnostic(error):
    phase = "operation"
    recovery = None
    if isinstance(error, PhaseFailure):
        phase, recovery, error = error.phase, error.recovery, error.cause

    if isinstance(error, maintenance.PaginationError):
        code = error.code
        message = f"{error} (page start {error.start})."
    elif isinstance(error, maintenance.InvalidParentError):
        code, message = "invalid_request", "Each parent must be an active top-level bibliographic item."
    elif isinstance(error, RequestError):
        code, message = "validation", str(error)
    elif isinstance(error, maintenance.transport.ProxyConfigurationError):
        code, message = "proxy_config", str(error)
    elif isinstance(error, HTTPError):
        code, message = "upstream_http", f"Zotero or storage returned HTTP {error.code}."
    elif isinstance(error, (json.JSONDecodeError, UnicodeDecodeError)):
        code, message = "invalid_json", "The response or local input is not valid UTF-8 JSON."
    elif isinstance(error, FileNotFoundError):
        code, message = "missing_file", "A maintenance file or directory was not found."
    elif isinstance(error, PermissionError):
        code, message = "filesystem", "The worker could not access maintenance files. Check service permissions."
    else:
        reason = error.reason if isinstance(error, URLError) else error
        if isinstance(reason, ssl.SSLCertVerificationError):
            code, message = "tls_certificate", "Python could not verify the upstream TLS certificate. Check its trust store."
        elif isinstance(reason, ssl.SSLError):
            code, message = "tls", "The worker could not complete the upstream TLS connection."
        elif isinstance(reason, TimeoutError):
            code, message = "network_timeout", "A Python proxy or upstream request timed out."
        elif isinstance(reason, socket.gaierror):
            code, message = "dns", "The worker could not resolve the proxy or network endpoint."
        elif type(reason).__module__ == "socks":
            code, message = "socks", "The SOCKS proxy rejected the connection or returned an invalid response."
        elif isinstance(error, (URLError, HTTPException, ConnectionError)):
            code, message = "network", "The worker could not complete the network request."
        elif isinstance(error, OSError):
            code, message = "io", "The worker encountered an I/O failure."
        else:
            code, message = "internal", "The worker encountered an unexpected error."

    if recovery:
        message = f"{recovery} {message}"
    return {"error": message, "diagnostic": {"code": code, "phase": phase}}


def private_directory(path, *, create=True):
    if create:
        path.mkdir(mode=0o700, exist_ok=True)
    info = path.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077:
        raise RequestError("Maintenance directories must be private and service-owned")
    return path


def bounded_int(args, name, default, maximum, minimum=0):
    value = args.get(name, default)
    if type(value) is not int or not minimum <= value <= maximum:
        raise RequestError(f"Invalid {name}")
    return value


def keys(values, minimum=0):
    if (not isinstance(values, list) or not minimum <= len(values) <= 50
            or any(not isinstance(k, str) or not maintenance.KEY.fullmatch(k) for k in values)
            or len(values) != len(set(values))):
        raise RequestError("Provide distinct Zotero keys, up to 50")
    return values


def read_snapshot(path):
    if path.is_symlink() or not path.is_file():
        raise RequestError("Snapshot or manifest is unavailable")
    return json.loads(evidence.read_limited(path, MAX_SNAPSHOT_BYTES))


def protected_evidence(api, records):
    protected_names = {"ai-use logs", *(name.casefold() for name in evidence.COLLECTIONS.values())}
    collections = {}
    start = 0
    total = None
    while total is None or start < total:
        page, headers = api.request(f"/collections?limit=100&start={start}", with_headers=True)
        try:
            count = int(headers["Total-Results"])
            if count < 0:
                raise ValueError
        except (KeyError, TypeError, ValueError) as error:
            raise maintenance.PaginationError("pagination_headers",
                                              "Zotero did not return a valid collection count", start) from error
        if total is not None and count != total:
            raise maintenance.PaginationError("library_changed", "Collections changed during discovery; rerun the scan", start)
        total = count
        if not isinstance(page, list) or len(page) > 100:
            raise maintenance.PaginationError("page_shape", "Zotero returned an invalid collection page", start)
        for entry in page:
            row = entry.get("data") if isinstance(entry, dict) else None
            key = entry.get("key") if isinstance(entry, dict) else None
            parent = row.get("parentCollection") if isinstance(row, dict) else None
            if (not isinstance(key, str) or not maintenance.KEY.fullmatch(key) or not isinstance(row, dict)
                    or not isinstance(row.get("name"), str)
                    or (parent not in (None, False) and not isinstance(parent, str))):
                raise maintenance.PaginationError("record_shape", "Zotero returned an invalid collection record", start)
            if key in collections:
                raise maintenance.PaginationError("pagination_inconsistent",
                                                  "Zotero returned duplicate collection keys; rerun the scan", start)
            collections[key] = row
        if start + len(page) > total or (not page and start < total):
            raise maintenance.PaginationError("pagination_inconsistent",
                                              "Zotero returned inconsistent collection pages; rerun the scan", start)
        start += len(page)

    protected = {key for key, row in collections.items() if row["name"].casefold() in protected_names}
    if not api.personal and api.group == evidence.GROUP:
        protected.add(evidence.ROOT)
    while True:
        children = {key for key, row in collections.items() if row.get("parentCollection") in protected}
        if children <= protected:
            break
        protected.update(children)
    items = set()
    for key, record in records.items():
        note = record.get("note") or ""
        tags = {tag.get("tag", "").casefold() for tag in record.get("tags", [])}
        if (protected.intersection(record.get("collections", []))
                or {"compliance", "ai-use evidence", "ai-use logs"}.intersection(tags)
                or re.search(r"ai-use evidence|reviewed plan sha-256|sha-256:\s*[0-9a-f]{64}", note, re.I)):
            items.add(key)
    # Protect the parent chain and everything beneath evidence parents.
    for key in list(items):
        while (parent := records.get(key, {}).get("parentItem")) and parent not in items:
            items.add(parent)
            key = parent
    while True:
        children = {key for key, row in records.items() if row.get("parentItem") in items}
        if children <= items:
            return items
        items.update(children)


def same_record(original, current):
    return bool(current and current["key"] == original["key"]
                and current.get("dateAdded") == original.get("dateAdded")
                and bool(current.get("deleted")) == bool(original.get("deleted"))
                and maintenance.comparable_metadata(current) == maintenance.comparable_metadata(original))


class GuardedWrites:
    """Apply one conditional update at a time and verify resulting state."""
    def __init__(self, api, version):
        self.api = api
        self.version = version

    def __getattr__(self, name):
        return getattr(self.api, name)

    def patch(self, old, changes):
        expected = old | changes
        _, error = self.api.write_once("/items", "POST",
                                       [{"key": old["key"], "version": old["version"], **changes}],
                                       self.version)
        page = self.api.readback(f"/items?itemKey={old['key']}&includeTrashed=1&limit=1")
        current = page[0]["data"] if len(page) == 1 else None
        if not same_record(expected, current) or current["version"] != self.version + 1:
            raise RuntimeError("Conditional update or readback failed") from error
        self.version = current["version"]
        return current


def merge_plan(api, selected, trash):
    plan = maintenance.plan_merge(api, selected)
    records = plan["records"]
    master = records[0]

    def normalized(record, field):
        value = (record.get(field) or "").strip()
        if field == "DOI":
            return re.sub(r"^(https?://(dx\.)?doi\.org/|doi:\s*)", "", value, flags=re.I).casefold()
        return " ".join(value.casefold().split()) if field == "title" else value.rstrip("/")

    for row in records[1:]:
        left, right = normalized(master, "DOI"), normalized(row, "DOI")
        if left and right and left != right:
            raise RequestError("Selected records have conflicting DOIs")
        strong_match = any(normalized(master, field) and normalized(master, field) == normalized(row, field)
                           for field in ("DOI", "url"))
        title_match = normalized(master, "title") and normalized(master, "title") == normalized(row, "title")
        disagree = any(master.get(field) and row.get(field) and master[field] != row[field]
                       for field in ("creators", "date"))
        if not strong_match and not (title_match and not disagree):
            raise RequestError("Each duplicate must share a DOI, URL or normalized title with the retained record")
    if len(merge_states(plan, trash)) > 100:
        raise RequestError("Consolidation affects too many records. Review a smaller selection")
    return plan


def merge_states(plan, trash):
    """Original and intended states for records that can change during consolidation."""
    master, *duplicates = plan["records"]
    states = {}
    if plan["changes"]:
        states[master["key"]] = (master, master | plan["changes"], plan["changes"].keys())
    for row in duplicates:
        for child in plan["children"][row["key"]]:
            states[child["key"]] = (child, child | {"parentItem": master["key"]}, ("parentItem",))
        if trash:
            states[row["key"]] = (row, row | {"deleted": 1}, ("deleted",))
    return states


def merge_keys(plan):
    return {record["key"] for record in plan["records"]} | {
        child["key"] for group in ("children", "attachment_descendants")
        for items in plan[group].values() for child in items}


def require_unprotected_merge(api, plan, records, trash):
    selected = merge_keys(plan)
    if protected_evidence(api, records).intersection(selected):
        raise RequestError("Consolidation would affect protected evidence")
    if trash:
        moved = {child["key"] for row in plan["records"][1:] for child in plan["children"][row["key"]]}
        referenced = maintenance.protected_note_keys(records, api.group, personal=api.personal,
                                                    ignore_parent_of=moved)
        if referenced.intersection(row["key"] for row in plan["records"][1:]):
            raise RequestError("A redundant reference is linked from another record")


def recovery_changes(backup, records):
    kind, payload = backup["kind"], backup["payload"]
    if kind == "merge":
        states = merge_states(payload["plan"], payload["trash"])
    elif kind == "notes":
        states = {
            row["key"]: (row, row | {"deleted": 1}, ("deleted",))
            for group in payload["groups"] for row in group["redundant"]
        }
    else:
        raise RequestError("This backup has no automatic recovery. Evidence can be verified independently")
    pending = []
    # Restore redundant parents before moving children back to them.
    ordered = sorted(states.items(), key=lambda entry: "deleted" not in entry[1][2])
    for key, (original, intended, fields) in ordered:
        current = records.get(key)
        if same_record(original, current):
            continue
        if (not same_record(intended, current) or current["version"] <= original["version"]):
            raise RequestError("A record differs from both backup states. Review it manually")
        changes = {field: original.get(field, 0 if field == "deleted" else [] if isinstance(
            intended[field], list) else "") for field in fields}
        pending.append({"current": current, "changes": changes})
    for entry in pending:
        original_parent = entry["changes"].get("parentItem")
        if original_parent:
            parent = records.get(original_parent)
            if not parent or (parent.get("deleted") and original_parent not in states):
                raise RequestError("An original parent is unavailable. Review the backup manually")
    return pending


class Worker:
    def __init__(self, request, token):
        self.args = request["args"]
        self.library = request["library"]
        if not re.fullmatch(r"/(?:users|groups)/[1-9][0-9]{0,19}", self.library):
            raise RequestError("Invalid library")
        scope, identifier = self.library[1:].split("/")
        self.api = maintenance.Zotero(int(identifier), token, personal=scope == "users", timeout=15, max_retries=1)
        self.state = private_directory(Path(request["state"]))
        self.plans = private_directory(self.state / "plans")
        self.backups = private_directory(self.state / "backups")
        self.allow_write = request["allowWrite"] is True
        self.token = token

    def path(self, directory, name):
        value = self.args.get(name)
        if not isinstance(value, str) or not ID.fullmatch(value):
            raise RequestError(f"Invalid {name}")
        return directory / f"{value}.json"

    def snapshot(self, path):
        snapshot = read_snapshot(path)
        if snapshot["library"] != self.library:
            raise RequestError("Snapshot unavailable for this library")
        return snapshot

    def save_plan(self, kind, payload, summary):
        identifier = secrets.token_hex(16)
        confirmation = f"APPLY {kind.upper()} {self.args['library']} {identifier}"
        expires = int(time.time()) + PLAN_LIFETIME
        snapshot = {"library": self.library, "kind": kind, "payload": payload, "summary": summary,
                    "expires": expires, "confirmation": confirmation}
        if len(json.dumps(snapshot, ensure_ascii=False).encode()) >= MAX_SNAPSHOT_BYTES // 2:
            raise RequestError("Plan is too large. Preview a smaller selection")
        maintenance.backup(snapshot, self.plans / f"{identifier}.json")
        return {"planId": identifier, "confirmation": confirmation,
                "expiresAtUnix": expires, "writeAuthorized": self.allow_write, **summary}

    def plan_merge(self):
        selected = keys(self.args.get("keys"), 2)
        trash = self.args.get("trash", False)
        if type(trash) is not bool:
            raise RequestError("trash must be a boolean")
        plan = merge_plan(self.api, selected, trash)
        records, _ = self.api.library_items()
        require_unprotected_merge(self.api, plan, records, trash)
        summary = {"retained": selected[0], "duplicates": selected[1:], "trash": trash,
                   "children": {key: [row["key"] for row in rows] for key, rows in plan["children"].items()},
                   "changes": plan["changes"], "conflicts": plan["conflicts"]}
        if not merge_states(plan, trash):
            return summary | {"planId": None}
        return self.save_plan("merge", {"plan": plan, "keys": selected, "trash": trash}, summary)

    def plan_notes(self):
        with at_phase("validate_request"):
            if self.args.keys() - {"library", "parents", "start", "limit"}:
                raise RequestError("Unknown argument for note cleanup.")
            parents = keys(self.args.get("parents", []))
            start = bounded_int(self.args, "start", 0, 100_000_000)
            limit = bounded_int(self.args, "limit", 20, 50, 1)
        with at_phase("scan_items"):
            records, _ = self.api.library_items()
        with at_phase("scan_collections"):
            protected = protected_evidence(self.api, records)
        with at_phase("match_notes"):
            matches = maintenance.plan_note_dedup(self.api, parents, records=records, excluded=protected)
        page = matches[start:start + limit]
        # Keep individual writes within a bounded operation, even for one large family.
        remaining = 50
        groups = []
        for group in page:
            count = len(group["redundant"])
            if count > remaining:
                if groups:
                    break
                group = group | {"redundant": group["redundant"][:remaining]}
                groups.append(group)
                break
            groups.append(group)
            remaining -= count
        next_start = start + len(groups)
        summary = {"groups": [{"parent": group["retained"]["parentItem"],
                               "retained": group["retained"]["key"],
                               "trash": [note["key"] for note in group["redundant"]],
                               "remainingInFamily": len(matches[start + i]["redundant"]) - len(group["redundant"])}
                              for i, group in enumerate(groups)],
                   "total": len(matches), "nextStart": next_start if next_start < len(matches) else None}
        if not groups:
            return summary | {"planId": None}
        with at_phase("save_plan"):
            return self.save_plan("notes", {"groups": groups}, summary)

    def reviewed_manifest(self, manifest_id, root):
        keys([root], 1)
        if not isinstance(manifest_id, str) or not ID.fullmatch(manifest_id):
            raise RequestError("Invalid manifestId")
        evidence_dir = private_directory(self.state / "evidence", create=False)
        staged = private_directory(evidence_dir / manifest_id, create=False)
        manifest = staged / "manifest.json"
        rows = read_snapshot(manifest)
        if not isinstance(rows, list) or not 1 <= len(rows) <= 20:
            raise RequestError("Provide 1 to 20 reviewed evidence files")
        for row in rows:
            filename = row["file"]
            if not isinstance(filename, str) or Path(filename).name != filename or filename == ".":
                raise RequestError("Evidence files must be beside the manifest")
        items = evidence.validate_entries(manifest, rows)
        if self.token and any(self.token.encode() in item.content or self.token in item.title
                              or self.token in item.activity for item in items):
            raise RequestError("Evidence contains a configured credential")
        archive = evidence.EvidenceArchive(self.api, root, self.library)
        summary = evidence.preview(items, self.api.group, root, personal=self.api.personal)
        return archive, items, summary

    def evidence(self, verify):
        manifest_id, root = self.args["manifestId"], self.args["root"]
        archive, items, summary = self.reviewed_manifest(manifest_id, root)
        if verify:
            return archive.archive(items, summary["plan_sha256"], verify_only=True)
        return self.save_plan("evidence", {"manifestId": manifest_id, "root": root,
                                           "digest": summary["plan_sha256"]}, summary)

    def list_backups(self):
        start = bounded_int(self.args, "start", 0, 100_000_000)
        limit = bounded_int(self.args, "limit", 20, 100, 1)
        backups = []
        for path in self.backups.glob("*.json"):
            if not ID.fullmatch(path.stem):
                continue
            row = read_snapshot(path)
            if row["library"] == self.library:
                backups.append({"backupId": path.stem, "kind": row["kind"], "createdAtUnix": row["created"]})
        backups.sort(key=lambda row: (row["createdAtUnix"], row["backupId"]), reverse=True)
        end = start + limit
        return {"items": backups[start:end], "nextStart": end if end < len(backups) else None, "total": len(backups)}

    def inspect_backup(self):
        path = self.path(self.backups, "backupId")
        row = self.snapshot(path)
        return {"backupId": path.stem, "kind": row["kind"], "createdAtUnix": row["created"],
                "summary": row["summary"]}

    def plan_recovery(self):
        path = self.path(self.backups, "backupId")
        backup = self.snapshot(path)
        records, _ = self.api.library_items()
        pending = recovery_changes(backup, records)
        summary = {"backupId": path.stem, "restore": [{"key": row["current"]["key"],
                                                      "fields": sorted(row["changes"])} for row in pending]}
        if not pending:
            return summary | {"planId": None}
        return self.save_plan("recovery", {"backupId": path.stem, "pending": pending}, summary)

    def apply(self):
        if not self.allow_write or not self.token:
            raise RequestError("Writes are disabled for this library")
        path = self.path(self.plans, "planId")
        snapshot = self.snapshot(path)
        if snapshot["confirmation"] != self.args.get("confirmation"):
            raise RequestError("Exact user confirmation from the preview is required")
        if time.time() >= snapshot["expires"]:
            raise RequestError("Plan expired. Generate a new preview")
        backup_path = self.backups / path.name
        if backup_path.exists():
            raise RequestError("Plan already used. Inspect its backup before proceeding")
        kind, payload = snapshot["kind"], snapshot["payload"]
        apply, result = self.prepare_apply(kind, payload)
        backup = snapshot | {"created": int(time.time())}
        if len(json.dumps(backup, ensure_ascii=False).encode()) >= MAX_SNAPSHOT_BYTES // 2:
            raise RequestError("Backup is too large for this operation. Use a smaller selection")
        maintenance.backup(backup, backup_path)
        try:
            verified = apply()
        except Exception as error:
            raise PhaseFailure("apply", error,
                               f"Apply stopped. Inspect backup {path.stem} before taking further action.") from None
        return {"backupId": path.stem, "status": "verified", **result, **(verified or {})}

    def prepare_apply(self, kind, payload):
        if kind == "evidence":
            archive, items, summary = self.reviewed_manifest(payload["manifestId"], payload["root"])
            if summary["plan_sha256"] != payload["digest"]:
                raise RequestError("Staged evidence changed since preview")
            return lambda: archive.archive(items, payload["digest"]), {}

        records, version = self.api.library_items()
        guard = GuardedWrites(self.api, version)
        if kind == "merge":
            plan, trash = payload["plan"], payload["trash"]
            if merge_plan(self.api, payload["keys"], trash) != plan:
                raise RequestError("Consolidation records changed since preview")
            require_unprotected_merge(self.api, plan, records, trash)
            return lambda: maintenance.apply_merge(guard, plan, trash), {}
        if kind == "notes":
            groups = payload["groups"]
            protected = protected_evidence(self.api, records)
            if any(row["key"] in protected or row["parentItem"] in protected
                   for group in groups for row in [group["retained"], *group["redundant"]]):
                raise RequestError("Cleanup would affect protected evidence")
            pending, validated = maintenance.validate_note_plan(self.api, groups, resuming=False)
            if validated != version:
                raise RequestError("Library changed during validation. Generate a new preview")
            return lambda: self.api.trash_notes(pending, validated), {"trashed": [row["key"] for row in pending]}
        if kind == "recovery":
            backup = self.snapshot(self.backups / f"{payload['backupId']}.json")
            pending = recovery_changes(backup, records)
            if backup["kind"] == "merge":
                require_unprotected_merge(self.api, backup["payload"]["plan"], records, False)
            if pending != payload["pending"]:
                raise RequestError("Recovery records changed since preview")

            def restore():
                for row in pending:
                    guard.patch(row["current"], row["changes"])

            return restore, {"restored": [row["current"]["key"] for row in pending]}
        raise RequestError("Unknown plan type")


def run(request, token):
    with at_phase("validate_request"):
        if (not isinstance(request, dict) or not isinstance(request.get("operation"), str)
                or not isinstance(request.get("args"), dict) or not isinstance(request.get("state"), str)
                or not Path(request["state"]).is_absolute() or type(request.get("allowWrite")) is not bool
                or not isinstance(request.get("library"), str)):
            raise RequestError("Invalid maintenance request envelope.")
        alias = "personal" if request["library"].startswith("/users/") else "group:" + request["library"].split("/")[-1]
        if request["args"].get("library") != alias:
            raise RequestError("Maintenance library alias does not match the selected library.")
    with at_phase("initialize"):
        worker = Worker(request, token)
    operations = {
        "plan_duplicate_consolidation": worker.plan_merge,
        "plan_child_note_cleanup": worker.plan_notes,
        "plan_evidence_archive": lambda: worker.evidence(False),
        "verify_evidence_archive": lambda: worker.evidence(True),
        "list_backups": worker.list_backups,
        "inspect_backup": worker.inspect_backup,
        "plan_backup_recovery": worker.plan_recovery,
        "apply_maintenance_plan": worker.apply,
    }
    with at_phase("validate_request"):
        operation = operations.get(request["operation"])
        if operation is None:
            raise RequestError("Unknown maintenance operation.")
    with at_phase("operation"), (worker.state / "worker.lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise RequestError("Another maintenance operation is running. Try again after it finishes") from None
        with contextlib.redirect_stdout(sys.stderr):
            return operation()


def main():
    os.umask(0o077)
    try:
        with at_phase("validate_request"):
            request = json.load(sys.stdin)
        return run(request, os.getenv("ZOTERO_API_KEY", ""))
    except Exception as error:
        return diagnostic(error)


if __name__ == "__main__":
    print(json.dumps(main() | {"diagnosticsVersion": DIAGNOSTICS_VERSION}))
