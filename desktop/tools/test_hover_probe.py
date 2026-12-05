"""Verify the workstation capture guard without a running compositor."""

import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "hover_probe", Path(__file__).with_name("hover-probe.py")
)
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


class HyprlandCaptureTest(unittest.TestCase):
    def setUp(self):
        self.window = {
            "title": "MNEMOSYNE",
            "xwayland": False,
            "address": "fixture",
            "at": [20, 40],
            "size": [640, 720],
            "monitor": 1,
            "floating": False,
        }
        self.captures = []
        self.change_during_capture = False
        for stub in (
            patch.object(probe, "run", side_effect=self.run_command),
            patch.object(probe.time, "sleep"),
            patch.object(probe, "changed", side_effect=[334, 0]),
            patch("sys.stdout", new=io.StringIO()),
        ):
            stub.start()
            self.addCleanup(stub.stop)

    def run_command(self, *command):
        if command[0] == "grim":
            self.captures.append(command[2])
            Path(command[3]).write_bytes(b"synthetic frame")
            if self.change_during_capture:
                self.window["address"] = "other window"
            return ""
        return json.dumps({
            "activewindow": self.window,
            "monitors": [{"id": 1, "scale": 1.25}],
            "version": {"version": "0.57.2"},
        }[command[-1]])

    def test_records_geometry_and_compare_results(self):
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "native"
            probe.probe_hyprland(output, "wayland", 3)
            result = json.loads((output / "results.json").read_text())
            self.assertEqual(self.captures, ["20,40 640x720"] * 3)
            self.assertEqual(result["output_scale"], 1.25)
            self.assertEqual(result["hover_residual_over_1pct"], 0)
            self.assertNotIn("address", result)
            self.assertEqual(
                {path.name for path in output.iterdir()},
                {"before.png", "hover.png", "after.png", "results.json"},
            )

    def test_rejects_an_unrelated_window_or_mismatched_backend(self):
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "reject"
            for title, xwayland in (("Unrelated window", False), ("MNEMOSYNE", True)):
                with self.subTest(title=title, xwayland=xwayland):
                    self.window.update(title=title, xwayland=xwayland)
                    with self.assertRaises(RuntimeError):
                        probe.probe_hyprland(output, "wayland", 3)
                    self.assertFalse(output.exists())
            self.assertEqual(self.captures, [])

    def test_withholds_images_if_focus_changes_during_capture(self):
        self.change_during_capture = True
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "discard"
            with self.assertRaisesRegex(RuntimeError, "changed during capture"):
                probe.probe_hyprland(output, "wayland", 3)
            self.assertFalse(output.exists())
