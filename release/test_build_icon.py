"""Synthetic unit tests for release/build_icon.py (no Swift/iconutil execution)."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import build_icon


class BuildIconTests(unittest.TestCase):
    def test_iconset_sizes_match_hig_entries(self):
        expected = [
            ("icon_16x16.png", 16),
            ("icon_16x16@2x.png", 32),
            ("icon_32x32.png", 32),
            ("icon_32x32@2x.png", 64),
            ("icon_128x128.png", 128),
            ("icon_128x128@2x.png", 256),
            ("icon_256x256.png", 256),
            ("icon_256x256@2x.png", 512),
            ("icon_512x512.png", 512),
            ("icon_512x512@2x.png", 1024),
        ]
        self.assertEqual(build_icon.ICONSET_SIZES, expected)
        self.assertEqual(len(build_icon.ICONSET_SIZES), 10)

    def test_validate_output_path_rejects_non_icns(self):
        with self.assertRaises(ValueError):
            build_icon.validate_output_path("/tmp/AppIcon.png")
        with self.assertRaises(ValueError):
            build_icon.validate_output_path("/tmp/AppIcon")
        self.assertEqual(
            build_icon.validate_output_path("/tmp/AppIcon.icns").suffix, ".icns"
        )

    def test_build_icon_invokes_swift_and_iconutil(self):
        with tempfile.TemporaryDirectory(prefix="telerush-build-icon-test-") as tmp:
            output = Path(tmp) / "nested" / "AppIcon.icns"
            calls = []

            def fake_run(args, **kwargs):
                calls.append([str(a) for a in args])
                if args[0] == "/usr/bin/iconutil":
                    Path(args[args.index("-o") + 1]).write_bytes(b"icns\x00\x00\x00\x08")

            with patch.object(build_icon.subprocess, "run", side_effect=fake_run):
                result = build_icon.build_icon(output)

            self.assertEqual(result, output)
            self.assertTrue(output.is_file())
            self.assertEqual(output.read_bytes()[:4], b"icns")
            self.assertEqual(len(calls), 2)
            self.assertEqual(calls[0][0], "/usr/bin/swift")
            self.assertEqual(calls[1][:3], ["/usr/bin/iconutil", "-c", "icns"])


if __name__ == "__main__":
    unittest.main()
