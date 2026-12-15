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


class PixelCountTest(unittest.TestCase):
    def test_reads_absolute_counts_with_and_without_a_normalized_fraction(self):
        for status, output, count in (
            (0, "0", 0),
            (0, "0 (0)\n", 0),
            (1, "3412", 3412),
            (1, "3412 (0.00740451)", 3412),
            (1, "1.25e+03 (2.7e-03)", 1250),
        ):
            with self.subTest(output=output), patch.object(probe.subprocess, "run") as run:
                run.return_value.returncode = status
                run.return_value.stderr = output
                self.assertEqual(probe.changed("before.png", "after.png"), count)

    def test_rejects_failed_and_malformed_comparisons(self):
        for status, output in ((2, "0"), (1, ""), (1, "0 warning"), (1, "3.5"), (1, "1 (2)")):
            with self.subTest(output=output), patch.object(probe.subprocess, "run") as run:
                run.return_value.returncode = status
                run.return_value.stderr = output
                with self.assertRaises(RuntimeError):
                    probe.changed("before.png", "after.png")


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
        self.scale = 1.25
        self.frame_sizes = ["800x900"] * 3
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
        if command[0] == "identify":
            return self.frame_sizes.pop(0)
        return json.dumps({
            "activewindow": self.window,
            "monitors": [{"id": 1, "scale": self.scale}],
            "version": {"version": "0.57.2"},
        }[command[-1]])

    def test_records_geometry_and_compare_results(self):
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "native"
            probe.probe_hyprland(output, "wayland", 3)
            result = json.loads((output / "results.json").read_text())
            self.assertEqual(self.captures, ["20,40 640x720"] * 3)
            self.assertEqual(result["output_scale"], 1.25)
            self.assertEqual(result["pixel_size"], [800, 900])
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

    def test_rejects_output_scale_changes(self):
        def change_scale(_delay):
            if self.captures:
                self.scale = 1.5

        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "discard"
            with patch.object(probe.time, "sleep", side_effect=change_scale):
                with self.assertRaisesRegex(RuntimeError, "output scale changed"):
                    probe.probe_hyprland(output, "wayland", 3)
            self.assertFalse(output.exists())

    def test_rejects_different_frame_sizes(self):
        self.frame_sizes[1] = "801x900"
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "discard"
            with self.assertRaisesRegex(RuntimeError, "different pixel dimensions"):
                probe.probe_hyprland(output, "wayland", 3)
            self.assertFalse(output.exists())

    def test_reports_an_unchanged_hover_frame(self):
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "discard"
            with patch.object(probe, "changed", return_value=0):
                metrics = probe.probe_hyprland(output, "wayland", 3)
            self.assertEqual(metrics["hover_changed_over_1pct"], 0)
            self.assertTrue((output / "hover.png").exists())
