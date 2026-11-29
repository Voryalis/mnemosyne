import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock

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
        self.worker.api.request.return_value = []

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
        self.worker.api.request.return_value = [
            {"key": "LOGS0000", "data": {"name": "AI-use logs"}},
            {"key": "LOGS0001", "data": {"name": "Subfolder", "parentCollection": "LOGS0000"}},
        ]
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


if __name__ == "__main__":
    unittest.main()
