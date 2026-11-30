"""Exercise maintenance worker operations against a synthetic Zotero transport."""

import contextlib
import hashlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit

from scripts import zotero_mcp as mcp


class ReleaseReadinessTest(unittest.TestCase):
    def setUp(self):
        state = tempfile.TemporaryDirectory()
        self.addCleanup(state.cleanup)
        self.state = Path(state.name)
        self.env = {"ZOTERO_API_KEY": "synthetic-release-key"}
        self.records = {
            "PARENT01": {"key": "PARENT01", "version": 1, "itemType": "book", "title": "Synthetic"},
            **{key: {"key": key, "version": version, "itemType": "note",
                     "parentItem": "PARENT01", "note": "<p>Synthetic duplicate</p>"}
               for version, key in enumerate(("CHILD001", "CHILD002", "CHILD003"), 2)},
        }
        self.collections = {"ROOT0001": {"key": "ROOT0001", "name": "AI-use logs"}}
        self.version = 4
        self.posts = []
        self.files = {}
        self.failure_at = None
        self.failure_code = None
        self.active_plan = None
        self.pending_upload = None
        self.uploaded = None
        transport = patch.object(mcp.maintenance.transport.Transport, "open", side_effect=self.open)
        transport.start()
        self.addCleanup(transport.stop)

    @staticmethod
    def response(data=None, *, raw=None, **headers):
        response = io.BytesIO(raw if raw is not None else json.dumps(data).encode())
        response.headers = headers
        return response

    def open(self, request, *, timeout, follow_redirects=True):
        url = urlsplit(request.full_url)
        method = request.get_method()
        if method == "POST":
            backup = self.state / "backups" / f"{self.active_plan}.json"
            self.assertTrue(backup.is_file(), "Write preceded its backup")
            self.assertEqual(backup.stat().st_mode & 0o777, 0o600)
        if url.netloc == "storage.zotero.org":
            self.assertEqual((method, url.path), ("POST", "/synthetic-upload"))
            self.assertIsNone(request.get_header("Zotero-api-key"))
            self.assertFalse(follow_redirects)
            self.uploaded = request.data
            self.posts.append((url.path, None))
            response = self.response(raw=b"")
            response.status = 201
            return response
        self.assertEqual(url.netloc, "api.zotero.org")
        self.assertEqual(request.get_header("Zotero-api-key"), self.env["ZOTERO_API_KEY"])
        scope, identifier, kind, *parts = url.path.strip("/").split("/")
        self.assertEqual((scope, identifier), ("groups", "42"))
        records = {"collections": self.collections, "items": self.records}[kind]
        if method == "GET":
            if parts and parts[1:] == ["file"]:
                return self.response(raw=self.files[parts[0]])
            if parts and parts[1:] == ["collections"]:
                return self.response([{"data": row} for row in records.values()
                                      if row.get("parentCollection") == parts[0]])
            if parts:
                if parts[0] not in records:
                    raise HTTPError(request.full_url, 404, "Fixture record missing", {}, None)
                return self.response({"data": records[parts[0]]})
            query = parse_qs(url.query)
            selected = query.get("itemKey", [",".join(records)])[0].split(",")
            rows = [{"key": key, "data": row} for key, row in records.items() if key in selected]
            return self.response(rows, **{"Total-Results": str(len(rows)),
                                          "Last-Modified-Version": str(self.version)})
        self.assertEqual(method, "POST")
        self.posts.append((url.path, request.data))
        if len(self.posts) == self.failure_at:
            if self.failure_code is None:
                raise TimeoutError("Synthetic interruption before commit")
            raise HTTPError(request.full_url, self.failure_code, "Fixture write denied", {}, None)
        if parts:
            key, endpoint = parts
            self.assertEqual(endpoint, "file")
            self.assertEqual(request.get_header("If-none-match"), "*")
            fields = parse_qs(request.data.decode())
            if "upload" in fields:
                self.assertEqual(fields["upload"], ["synthetic-upload"])
                self.assertEqual(self.pending_upload[0], key)
                self.assertEqual(hashlib.md5(self.uploaded, usedforsecurity=False).hexdigest(),
                                 self.pending_upload[1])
                self.files[key] = self.uploaded
                records[key]["md5"] = self.pending_upload[1]
                return self.response(raw=b"")
            self.pending_upload = key, fields["md5"][0]
            return self.response({"url": "https://storage.zotero.org/synthetic-upload",
                                  "contentType": "application/octet-stream", "prefix": "",
                                  "suffix": "", "uploadKey": "synthetic-upload"})
        change, = json.loads(request.data)
        key = change["key"]
        if key in records:
            self.assertEqual(request.get_header("If-unmodified-since-version"), str(self.version))
            self.assertEqual(change["version"], records[key]["version"])
        else:
            self.assertEqual(change["version"], 0)
            self.assertIsNone(request.get_header("If-unmodified-since-version"))
        self.version += 1
        records[key] = records.get(key, {}) | change | {"version": self.version}
        return self.response({"successful": {"0": {"data": records[key]}}})

    def call(self, operation, *, writable=True, **args):
        request = {"operation": operation, "library": "/groups/42",
                   "args": {"library": "group:42", **args},
                   "state": str(self.state), "allowWrite": writable}
        with (patch.dict(mcp.os.environ, self.env, clear=True),
              patch.object(mcp.sys, "stdin", io.StringIO(json.dumps(request))),
              contextlib.redirect_stderr(io.StringIO())):
            return mcp.main()

    def apply(self, plan, **overrides):
        self.active_plan = plan["planId"]
        return self.call("apply_maintenance_plan",
                         **({"planId": plan["planId"], "confirmation": plan["confirmation"]} | overrides))

    def stage_evidence(self):
        manifest_id = "a" * 32
        stage = self.state / "evidence" / manifest_id
        stage.parent.mkdir(mode=0o700)
        stage.mkdir(mode=0o700)
        content = b"Synthetic release evidence only.\n"
        source = stage / "reviewed.txt"
        source.write_bytes(content)
        manifest = stage / "manifest.json"
        mcp.evidence.write_manifest(manifest, [("maintenance", str(source), "Synthetic", "Release check")])
        digest = hashlib.sha256(content).hexdigest()
        self.assertEqual(json.loads(manifest.read_text())[0]["sha256"], digest)
        return {"manifestId": manifest_id, "root": "ROOT0001"}, digest

    def test_evidence_archive_resumes_and_independently_checks_bytes_without_writes(self):
        args, digest = self.stage_evidence()
        plan = self.call("plan_evidence_archive", **args)
        self.assertEqual(self.posts, [])
        self.assertEqual(self.call("list_backups")["total"], 0)
        self.failure_at = 6  # Four collections and attachment metadata precede upload authorization.
        stopped = self.apply(plan)
        self.assertEqual(stopped["diagnostic"]["phase"], "apply")
        self.assertIn(plan["planId"], stopped["error"])
        self.assertEqual(self.call("inspect_backup", backupId=plan["planId"])["kind"], "evidence")
        self.assertEqual(len(self.files), 0)
        self.assertEqual(len(self.posts), 6)
        self.assertTrue(self.posts[-1][0].endswith("/file"))
        self.assertEqual([row["itemType"] for row in self.records.values()].count("attachment"), 1)
        self.assertEqual([row["itemType"] for row in self.records.values()].count("note"), 3)
        self.assertIn("already used", self.apply(plan)["error"])
        self.assertIn("no automatic recovery",
                      self.call("plan_backup_recovery", backupId=plan["planId"])["error"])

        completed = self.apply(self.call("plan_evidence_archive", **args))
        self.assertEqual(completed.get("status"), "verified", completed)
        attachment, = completed["items"]
        self.assertEqual(attachment["sha256"], digest)
        self.assertIn(attachment["key"], self.records[completed["index"]]["note"])
        writes = list(self.posts)
        verified = self.call("verify_evidence_archive", writable=False, **args)
        self.assertEqual(verified["items"], completed["items"])
        self.assertEqual(verified["index"], completed["index"])
        repeated = self.apply(self.call("plan_evidence_archive", **args))
        self.assertEqual(repeated["index"], completed["index"])
        self.assertEqual(repeated["items"], completed["items"])
        self.assertEqual(self.posts, writes)

        stored = self.files[attachment["key"]]
        self.files[attachment["key"]] = b"X" + stored[1:]
        self.assertIn("error", self.call("verify_evidence_archive", **args))
        self.assertEqual(self.posts, writes)

    def test_partial_cleanup_recovers_only_changed_notes_with_guarded_restore(self):
        plan = self.call("plan_child_note_cleanup", parents=["PARENT01"])
        self.assertNotIn("error", plan)
        self.assertEqual(plan["groups"][0]["trash"], ["CHILD002", "CHILD003"])
        self.assertIn("confirmation", self.apply(plan, confirmation="invalid")["error"])
        self.assertIn("disabled", self.apply(plan, writable=False)["error"])
        self.assertEqual(self.posts, [])
        self.assertEqual(self.call("list_backups")["total"], 0)

        self.failure_at = 2
        self.failure_code = 403
        stopped = self.apply(plan)
        self.assertEqual(stopped["diagnostic"], {"phase": "apply", "code": "upstream_http"})
        self.assertIn("HTTP 403", stopped["error"])
        self.assertIn(plan["planId"], stopped["error"])
        self.assertEqual(len(self.posts), 2)
        self.assertEqual(self.records["CHILD002"]["deleted"], 1)
        self.assertFalse(self.records["CHILD003"].get("deleted"))
        backups = self.call("list_backups")
        self.assertEqual([row["backupId"] for row in backups["items"]], [plan["planId"]])

        recovery = self.call("plan_backup_recovery", backupId=plan["planId"])
        self.assertEqual(recovery["restore"], [{"key": "CHILD002", "fields": ["deleted"]}])
        self.assertIn("confirmation", self.apply(recovery, confirmation=plan["confirmation"])["error"])
        self.version += 1
        self.records["CHILD002"]["version"] = self.version
        self.assertIn("changed since preview", self.apply(recovery)["error"])
        self.assertEqual(len(self.posts), 2)
        self.assertEqual(self.call("list_backups")["total"], 1)

        recovery = self.call("plan_backup_recovery", backupId=plan["planId"])
        restored = self.apply(recovery)
        self.assertEqual(restored["restored"], ["CHILD002"])
        self.assertEqual(restored["status"], "verified")
        self.assertEqual(self.records["CHILD002"]["deleted"], 0)
        self.assertEqual(self.call("inspect_backup", backupId=recovery["planId"])["kind"], "recovery")
        self.assertIn("already used", self.apply(recovery)["error"])
        self.assertIsNone(self.call("plan_backup_recovery", backupId=plan["planId"])["planId"])
        self.assertEqual(len(self.posts), 3)
