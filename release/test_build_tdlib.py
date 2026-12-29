"""Synthetic-only tests for the offline TDLib release builder."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import build_tdlib


class BuildTdlibTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.src = self.root / "source"
        self.src.mkdir()
        self.cmake = self.root / "cmake"
        self.cmake.touch()
        self.cmake.chmod(0o755)
        self.openssl = self.root / "openssl"
        self.openssl.mkdir()
        self.gperf = self.root / "gperf"
        self.gperf.touch()
        self.gperf.chmod(0o755)

    def patch_discovery(self):
        return patch.multiple(build_tdlib, SOURCE=self.src)

    def test_discovery_fails_closed_for_each_missing_input(self):
        with self.patch_discovery():
            with self.assertRaisesRegex(ValueError, "CMake"):
                build_tdlib.discover(self.root / "missing", self.openssl, self.gperf)
        with self.patch_discovery():
            with self.assertRaisesRegex(ValueError, "source"):
                with patch.object(build_tdlib, "SOURCE", self.root / "missing"):
                    build_tdlib.discover(self.cmake, self.openssl, self.gperf)
            with self.assertRaisesRegex(ValueError, "OpenSSL"):
                build_tdlib.discover(self.cmake, self.root / "missing", self.gperf)
            with self.assertRaisesRegex(ValueError, "gperf"):
                build_tdlib.discover(self.cmake, self.openssl, self.root / "missing")

    def test_openssl_allows_only_the_fixed_trusted_cellar_symlink(self):
        opt = self.root / "opt/openssl@3"
        cellar = self.root / "Cellar/openssl@3"
        versioned = cellar / "3.6.3"
        versioned.mkdir(parents=True)
        opt.parent.mkdir()
        opt.symlink_to(versioned)
        with self.patch_discovery(), \
                patch.object(build_tdlib, "OPENSSL", opt), \
                patch.object(build_tdlib, "OPENSSL_CELLAR", cellar):
            _, resolved, _ = build_tdlib.discover(self.cmake, None, self.gperf)
        self.assertEqual(resolved, versioned.resolve())

        elsewhere = self.root / "elsewhere"
        elsewhere.mkdir()
        bad_opt = self.root / "other-opt/openssl@3"
        bad_opt.parent.mkdir()
        bad_opt.symlink_to(elsewhere)
        with self.patch_discovery(), \
                patch.object(build_tdlib, "OPENSSL", bad_opt), \
                patch.object(build_tdlib, "OPENSSL_CELLAR", cellar):
            with self.assertRaisesRegex(ValueError, "OpenSSL"):
                build_tdlib.discover(self.cmake, None, self.gperf)

    def test_output_collision_preserves_existing_contents(self):
        output = self.root / "owned"
        output.mkdir()
        marker = output / "keep"
        marker.write_text("owner")
        with self.assertRaisesRegex(ValueError, "new directory"):
            build_tdlib.create_output(output)
        self.assertEqual(marker.read_text(), "owner")

    def test_build_uses_offline_source_and_path_remapping(self):
        captured = []
        def run(command, *, output, env, name):
            captured.append((list(map(str, command)), env, name))
            (output / "build").mkdir(exist_ok=True)
            (output / "build/libtdjson.dylib").write_bytes(b"synthetic")

        output = self.root / "new-output"
        expected_library = output.resolve() / "build/libtdjson.dylib"
        with self.patch_discovery(), patch.object(build_tdlib, "run_logged", side_effect=run), \
                patch.object(build_tdlib, "verify", return_value=expected_library) as verify:
            result = build_tdlib.build(output, cmake=self.cmake,
                                       openssl=self.openssl, gperf=self.gperf)
        self.assertEqual(result, expected_library)
        self.assertEqual([item[2] for item in captured], ["configure", "build"])
        command = captured[0][0]
        self.assertIn(str(self.src), command)
        self.assertIn("-DCMAKE_OSX_ARCHITECTURES=arm64", command)
        self.assertIn("-DCMAKE_OSX_DEPLOYMENT_TARGET=27.2", command)
        c_flags = next(arg for arg in command if arg.startswith("-DCMAKE_C_FLAGS="))
        cxx_flags = next(arg for arg in command if arg.startswith("-DCMAKE_CXX_FLAGS="))
        self.assertIn(f"-ffile-prefix-map={Path.home()}=/home/build", c_flags)
        self.assertIn(f"-ffile-prefix-map={output.resolve()}=/build", c_flags)
        self.assertIn(f"-ffile-prefix-map={Path.home()}=/home/build", cxx_flags)
        self.assertIn(f"-ffile-prefix-map={output.resolve()}=/build", cxx_flags)
        self.assertEqual(captured[0][1]["MACOSX_DEPLOYMENT_TARGET"], "27.2")
        verify.assert_called_once_with(result)

    def test_verify_rejects_missing_output_and_private_paths(self):
        library = self.root / "missing.dylib"
        with self.assertRaisesRegex(ValueError, "did not produce"):
            build_tdlib.verify(library)
        library.touch()
        def fake_run(command, **kwargs):
            if command[0] == "/strings":
                return type("Result", (), {"stdout": f"leak {Path.home()}"})()
            return type("Result", (), {"stdout": "arm64"})()
        with patch.object(build_tdlib.shutil, "which",
                          side_effect=lambda name: {"lipo": "/lipo", "otool": None,
                                                    "strings": "/strings"}.get(name)), \
                patch.object(build_tdlib.subprocess, "run", side_effect=fake_run):
            with self.assertRaisesRegex(ValueError, "private build path"):
                build_tdlib.verify(library)

    def test_verify_accepts_only_in_tree_library_symlink(self):
        build_dir = self.root / "build"
        build_dir.mkdir()
        versioned = build_dir / "libtdjson.1.8.72.dylib"
        versioned.write_bytes(b"synthetic")
        link = build_dir / "libtdjson.dylib"
        link.symlink_to(versioned.name)
        with patch.object(build_tdlib.shutil, "which", return_value=None):
            self.assertEqual(build_tdlib.verify(link), versioned.resolve())

        link.unlink()
        outside = self.root / "outside.dylib"
        outside.write_bytes(b"synthetic")
        link.symlink_to(outside)
        with self.assertRaisesRegex(ValueError, "invalid library link"):
            build_tdlib.verify(link)

        link.unlink()
        link.symlink_to(build_dir / "missing.dylib")
        with self.assertRaisesRegex(ValueError, "invalid library link"):
            build_tdlib.verify(link)

    def test_subprocess_failure_is_generic_and_does_not_print_log_contents(self):
        output = self.root / "owned"
        output.mkdir()
        with patch.object(build_tdlib.subprocess, "run",
                          side_effect=OSError("private path /Users/example")):
            with self.assertRaisesRegex(ValueError, "private local log") as error:
                build_tdlib.run_logged(["cmake"], output=output, env={}, name="build")
        self.assertNotIn("/Users/example", str(error.exception))


if __name__ == "__main__":
    unittest.main()
