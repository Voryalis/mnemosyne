import contextlib
import io
import json
import ssl
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError, URLError

from scripts import zotero_mcp as mcp


class MaintenanceWorkerTest(unittest.TestCase):
    def setUp(self):
        state = tempfile.TemporaryDirectory()
        self.addCleanup(state.cleanup)
        self.request = {"library": "/groups/42", "args": {"library": "group:42"},
                        "state": state.name, "allowWrite": True}
        self.worker = mcp.Worker(self.request, "mock-key")
        self.worker.api = Mock(group=42, personal=False)
        self.parent = {"key": "PARENT01", "version": 1, "itemType": "book", "title": "Book"}
        self.first = {"key": "CHILD001", "version": 2, "itemType": "note",
                      "parentItem": "PARENT01", "note": "<p>Same</p>"}
        self.second = self.first | {"key": "CHILD002", "version": 3}
        self.records = {row["key"]: row for row in [self.parent, self.first, self.second]}
        self.worker.api.library_items.return_value = (self.records, 3)
        self.worker.api.request.return_value = ([], {"Total-Results": "0"})

    def test_confirmed_cleanup_creates_backup_before_write_and_cannot_replay(self):
        plan = self.worker.plan_notes()
        self.assertEqual(plan["groups"][0]["trash"], ["CHILD002"])
        self.worker.args["planId"] = plan["planId"]
        self.worker.args["confirmation"] = "wrong"
        with self.assertRaisesRegex(mcp.RequestError, "confirmation"):
            self.worker.apply()
        self.worker.api.trash_notes.assert_not_called()
        self.worker.args["confirmation"] = plan["confirmation"]

        def check_backup(pending, version):
            snapshot = json.loads((self.worker.backups / f"{plan['planId']}.json").read_text())
            self.assertEqual(snapshot["kind"], "notes")
            self.assertEqual(pending, [self.second])
            self.assertEqual(version, 3)

        self.worker.api.trash_notes.side_effect = check_backup
        self.assertEqual(self.worker.apply()["status"], "verified")
        with self.assertRaisesRegex(mcp.RequestError, "already used"):
            self.worker.apply()
        self.worker.api.trash_notes.assert_called_once()

        self.records["CHILD002"] = self.second | {"deleted": 1, "version": 4}
        self.worker.args["backupId"] = plan["planId"]
        backup = self.worker.inspect_backup()
        self.assertEqual(backup["kind"], "notes")
        recovery = self.worker.plan_recovery()
        self.assertEqual(recovery["restore"], [{"key": "CHILD002", "fields": ["deleted"]}])
        self.records["CHILD002"]["note"] = "Unexpected edit"
        with self.assertRaisesRegex(mcp.RequestError, "differs"):
            self.worker.plan_recovery()

    def test_failed_apply_keeps_recovery_id_without_revealing_the_exception(self):
        plan = self.worker.plan_notes()
        self.worker.args.update(planId=plan["planId"], confirmation=plan["confirmation"])
        self.worker.api.trash_notes.side_effect = URLError(TimeoutError("https://private.example/"))
        with self.assertRaises(mcp.PhaseFailure) as failure:
            self.worker.apply()
        result = mcp.diagnostic(failure.exception)
        self.assertEqual({"phase": "apply", "code": "network_timeout"}, result["diagnostic"])
        self.assertIn(plan["planId"], result["error"])
        self.assertNotIn("private.example", result["error"])
        self.assertTrue((self.worker.backups / f"{plan['planId']}.json").is_file())

    def test_read_only_and_wrong_library_cannot_apply(self):
        plan = self.worker.plan_notes()
        self.worker.args.update(planId=plan["planId"], confirmation=plan["confirmation"])
        self.worker.allow_write = False
        with self.assertRaisesRegex(mcp.RequestError, "disabled"):
            self.worker.apply()
        self.worker.allow_write = True
        self.worker.library = "/users/42"
        with self.assertRaisesRegex(mcp.RequestError, "unavailable"):
            self.worker.apply()
        self.worker.api.trash_notes.assert_not_called()

    def test_evidence_collection_and_descendants_are_exempt_from_cleanup(self):
        self.parent["collections"] = ["LOGS0001"]
        self.worker.api.request.return_value = ([
            {"key": "LOGS0000", "data": {"name": "AI-use logs"}},
            {"key": "LOGS0001", "data": {"name": "Subfolder", "parentCollection": "LOGS0000"}},
        ], {"Total-Results": "2"})
        self.assertIsNone(self.worker.plan_notes()["planId"])
        self.worker.api.trash_notes.assert_not_called()

    def test_archive_manifest_cannot_reference_files_outside_its_staging_directory(self):
        stage = Path(self.request["state"]) / "evidence" / ("1" * 32)
        stage.parent.mkdir(mode=0o700)
        stage.mkdir(mode=0o700)
        (stage / "manifest.json").write_text(json.dumps([{"file": "../../private.txt"}]))
        with self.assertRaisesRegex(mcp.RequestError, "beside"):
            self.worker.reviewed_manifest(stage.name, "ROOT0001")

    def test_merge_trash_blocks_links_and_recovery_can_undo_a_partial_merge(self):
        duplicate = self.parent | {"key": "PARENT02", "version": 2, "tags": [{"tag": "source"}]}
        child = self.first | {"parentItem": "PARENT02"}
        self.worker.api.item.side_effect = {"PARENT01": self.parent, "PARENT02": duplicate}.get
        self.worker.api.children.side_effect = {"PARENT01": [], "PARENT02": [child]}.get
        plan = mcp.merge_plan(self.worker.api, ["PARENT01", "PARENT02"], True)
        original = {row["key"]: row for row in (self.parent, duplicate, child)}
        linked = original | {"LINK0001": self.second | {"key": "LINK0001",
                            "note": '<a href="https://www.zotero.org/groups/42/items/PARENT02">link</a>'}}
        with self.assertRaisesRegex(mcp.RequestError, "linked"):
            mcp.require_unprotected_merge(self.worker.api, plan, linked, True)
        mcp.require_unprotected_merge(self.worker.api, plan, original, True)
        master = self.parent | {"tags": duplicate["tags"], "version": 4}
        moved = child | {"parentItem": "PARENT01", "version": 5}
        current = original | {"PARENT01": master, "CHILD001": moved}
        pending = mcp.recovery_changes({"kind": "merge", "payload": {"plan": plan, "trash": True}}, current)
        self.assertEqual(pending, [{"current": master, "changes": {"tags": []}},
                                   {"current": moved, "changes": {"parentItem": "PARENT02"}}])

    def test_guarded_write_restores_trash_using_expected_library_and_record_versions(self):
        old = self.second | {"deleted": 1, "version": 4}
        self.worker.api.write_once.return_value = (None, None)
        self.worker.api.readback.return_value = [{"data": self.second | {"version": 5}}]
        guard = mcp.GuardedWrites(self.worker.api, 4)
        guard.patch(old, {"deleted": 0})
        self.worker.api.write_once.assert_called_once_with(
            "/items", "POST", [{"key": "CHILD002", "version": 4, "deleted": 0}], 4)
        self.assertEqual(guard.version, 5)


class DiagnosticTest(unittest.TestCase):
    def setUp(self):
        state = tempfile.TemporaryDirectory()
        self.addCleanup(state.cleanup)
        self.request = {"operation": "plan_child_note_cleanup", "library": "/groups/42",
                        "args": {"library": "group:42"}, "state": state.name, "allowWrite": False}
        self.items = "/items?includeTrashed=1&limit=100&start="
        self.collections = "/collections?limit=100&start="

    def run_worker(self, responses):
        def request(api, path, *, with_headers):
            self.assertTrue(with_headers)
            payload = responses[path]
            if isinstance(payload, Exception):
                raise payload
            return payload

        with patch.object(mcp.maintenance.Zotero, "request", request), patch.object(
                mcp.sys, "stdin", io.StringIO(json.dumps(self.request))), contextlib.redirect_stderr(io.StringIO()):
            return mcp.main()

    def test_reports_proxy_tls_network_and_invalid_utf8_without_exception_details(self):
        detail = "https://private.example/?key=secret%2B"
        errors = [
            (URLError(ssl.SSLCertVerificationError(1, detail)), "tls_certificate"),
            (URLError(TimeoutError(detail)), "network_timeout"),
            (URLError(OSError(detail)), "network"),
            (HTTPError(detail, 403, detail, {}, None), "upstream_http"),
            (json.JSONDecodeError(detail, detail, 0), "invalid_json"),
        ]
        for error, code in errors:
            with self.subTest(code=code):
                report = self.run_worker({self.items + "0": error})
                self.assertEqual({"phase": "scan_items", "code": code}, report["diagnostic"])
                self.assertNotIn("private.example", json.dumps(report))
                self.assertNotIn("secret", json.dumps(report))

    def test_reports_item_headers_shape_and_version_changes(self):
        item = {"data": {"key": "PARENT01", "version": 1, "itemType": "book"}}
        headers = {"Total-Results": "2", "Last-Modified-Version": "3"}
        cases = [
            ({self.items + "0": ([], {})}, "pagination_headers"),
            ({self.items + "0": ({"title": "private"}, headers)}, "page_shape"),
            ({self.items + "0": ([{"data": {"key": "private"}}], headers)}, "record_shape"),
            ({self.items + "0": ([item], headers), self.items + "1": ([], headers)}, "pagination_inconsistent"),
            ({self.items + "0": ([item], headers), self.items + "1": ([], headers |
                {"Last-Modified-Version": "4"})}, "library_changed"),
        ]
        for responses, code in cases:
            with self.subTest(code=code):
                report = self.run_worker(responses)
                self.assertEqual({"phase": "scan_items", "code": code}, report["diagnostic"])
                self.assertNotIn("private", json.dumps(report))

    def test_follows_short_collection_pages_and_rejects_repeated_rows(self):
        collection = {"key": "LOGS0000", "data": {"name": "private"}}
        first = {self.items + "0": ([], {"Total-Results": "0", "Last-Modified-Version": "0"}),
                 self.collections + "0": ([collection], {"Total-Results": "2"})}
        report = self.run_worker(first | {self.collections + "1": ([collection], {"Total-Results": "2"})})
        self.assertEqual({"phase": "scan_collections", "code": "pagination_inconsistent"}, report["diagnostic"])
        self.assertNotIn("private", json.dumps(report))
        second = collection | {"key": "LOGS0001"}
        success = self.run_worker(first | {self.collections + "1": ([second], {"Total-Results": "2"})})
        self.assertEqual({"groups": [], "total": 0, "nextStart": None, "planId": None}, success)

    def test_rejects_invalid_request_arguments_before_network(self):
        self.request["args"]["parents"] = ["https://private.example"]
        error = self.run_worker({})
        self.assertEqual({"phase": "validate_request", "code": "validation"}, error["diagnostic"])
        self.assertNotIn("private.example", error["error"])
        self.request["args"] = {"library": "group:43"}
        error = self.run_worker({})
        self.assertEqual({"phase": "validate_request", "code": "validation"}, error["diagnostic"])


if __name__ == "__main__":
    unittest.main()
