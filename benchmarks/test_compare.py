import csv
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import compare


class ComparisonTests(unittest.TestCase):
    def test_rotation(self):
        cells = list(compare.schedule(list(compare.BINARIES), compare.MODES,
                                      compare.VARIANTS, 10))
        self.assertEqual(len(set(cells)), 176)
        self.assertEqual([cells[i][0] for i in range(0, 64, 16)],
                         ["rune", "iced", "slint", "blood"])

    def setUp(self):
        def mock(name, **kwargs):
            p = patch("compare." + name, **kwargs)
            self.addCleanup(p.stop)
            return p.start()

        self.launch = mock("subprocess.Popen")
        self.child = self.launch.return_value
        self.child.pid = 42
        self.child.poll.return_value = None
        self.sleep = mock("time.sleep")
        self.capture = mock("capture", side_effect=["2.5 500", "Footprint: 1 MB"])

    def test_marker_and_offset(self):
        def launch(argv, **kwargs):
            self.assertEqual(argv, [str(compare.BINARIES["blood"]), "--empty", "--tdlib"])
            kwargs["stdout"].write(b"private diagnostic\nTELERUSH_TDLIB_OK\n")
            return self.child

        self.launch.side_effect = launch
        with patch("compare.time.monotonic", side_effect=[10, 11, 13.25]):
            row = compare.measure("blood", "empty", "tdlib", 3)
        self.sleep.assert_called_once_with(2)
        self.assertEqual(row["sample_offset_s"], 3.25)
        self.assertEqual(row["physical_footprint_bytes"], 1048576)
        self.assertEqual(row["ps_rss_kib"], 500)
        self.assertNotIn("private", str(row))
        self.child.terminate.assert_called_once()
        self.child.wait.assert_called_once()

    def test_marker_required(self):
        row = compare.measure("iced", "demo", "tdlib", 3)
        self.assertEqual(row["status"], "missing_marker")
        self.assertNotIn("ps_cpu_pct", row)

    def test_early_exit(self):
        self.child.poll.return_value = 1
        self.assertEqual(compare.measure("rune", "demo", "ui", 3)["status"], "exited")
        self.launch.assert_called_once()
        self.assertEqual(
            self.launch.call_args.args[0],
            [str(compare.BINARIES["rune"]), "--demo"],
        )
        self.capture.assert_not_called()
        self.child.terminate.assert_not_called()
        self.child.wait.assert_called_once()

    def test_demo_flag_only_for_rune_demo(self):
        self.child.poll.return_value = 1
        compare.measure("rune", "empty", "ui", 3)
        self.assertEqual(
            self.launch.call_args.args[0],
            [str(compare.BINARIES["rune"]), "--empty"],
        )
        for app in ("blood", "iced", "slint"):
            compare.measure(app, "demo", "ui", 3)
            self.assertEqual(
                self.launch.call_args.args[0],
                [str(compare.BINARIES[app])],
            )

    def test_interrupt_escalates_and_reaps(self):
        self.sleep.side_effect = KeyboardInterrupt
        self.child.wait.side_effect = [subprocess.TimeoutExpired("app", 3), -9]
        with self.assertRaises(KeyboardInterrupt):
            compare.measure("slint", "demo", "ui", 3)
        self.child.terminate.assert_called_once()
        self.child.kill.assert_called_once()
        self.assertEqual(self.child.wait.call_count, 2)

    def test_csv_and_replay(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "test.csv"
            args = ["compare.py", "--output", str(path), "--app", "iced", "--mode",
                    "demo", "--variant", "ui", "--runs", "3"]
            self.capture.side_effect = ["50 999", "", "1 20", "Footprint: 100 B",
                                        "3 40", "", "invalid"]
            with patch("sys.platform", "darwin"), patch("sys.argv", args), \
                    patch("compare.platform.mac_ver", return_value=("15",)), \
                    patch("compare.platform.machine", return_value="arm64"), \
                    patch("sys.stdout", new_callable=io.StringIO) as report:
                compare.main()
                with patch("sys.stderr", io.StringIO()), self.assertRaises(SystemExit):
                    compare.main()
            with path.open() as stream:
                rows = list(csv.DictReader(stream))
            self.assertEqual([r["warmup"] for r in rows], ["1", "0", "0", "0"])
            with patch("sys.argv", ["compare.py", "--summary", str(path)]), \
                    patch("sys.stdout", new_callable=io.StringIO) as replay:
                compare.main()
            self.assertEqual(self.launch.call_count, 4)
            self.assertEqual(report.getvalue(), replay.getvalue())
            self.assertIn("valid=2/3", report.getvalue())
            self.assertIn("physical_footprint_bytes n=1", report.getvalue())
            self.assertIn("ps_rss_kib n=2 median=30.0 range=20.0..40.0", report.getvalue())
