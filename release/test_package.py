"""Synthetic tests only: no native binaries, builds, login, network, or signing."""

import argparse
import os
from pathlib import Path
import plistlib
import tempfile
import unittest
from unittest.mock import patch

import package


class PackageTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="telerush-package-test-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)

    def file(self, name, contents=b"synthetic"):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(contents)
        return path

    def test_build_is_offline_locked_and_remapped(self):
        command = package.build_command(self.root)
        self.assertIn("--offline", command)
        self.assertIn("--locked", command)
        self.assertIn("aarch64-apple-darwin", command)
        self.assertEqual(command[-1], str(self.root / "target"))
        with patch.dict(os.environ, {"RUSTFLAGS": "untrusted",
                                    "DYLD_LIBRARY_PATH": "/untrusted"}):
            env = package.build_env(self.root)
        self.assertNotIn("DYLD_LIBRARY_PATH", env)
        self.assertNotIn("RUSTFLAGS", env)
        self.assertEqual(env["SDKROOT"], package.SDK)
        self.assertEqual(env["MACOSX_DEPLOYMENT_TARGET"], "27.2")
        self.assertEqual(env["TELERUSH_TDLIB_DEV_ROOT"], "")
        self.assertIn(f"{package.ROOT}=/telerush", env["CARGO_ENCODED_RUSTFLAGS"])
        self.assertIn(f"{Path.home()}=/home/build", env["CARGO_ENCODED_RUSTFLAGS"])

    def test_api_credentials_file_validation_and_isolated_build_env(self):
        api_id, api_hash = "12345", "a" * 32
        credentials = self.file(
            "credentials.txt",
            f"api_id={api_id}\napi_hash={api_hash}\n".encode())
        self.assertEqual(package.api_credentials(credentials), (api_id, api_hash))
        with self.assertRaises(ValueError):
            package.api_credentials(self.file(
                "duplicate.txt",
                f"api_id={api_id}\napi_id=2\napi_hash={api_hash}".encode()))
        with self.assertRaises(ValueError):
            package.api_credentials(self.file("bad.txt", b"api_id=0\napi_hash=nope"))
        link = self.root / "linked.txt"
        link.symlink_to(credentials)
        with self.assertRaises(ValueError):
            package.api_credentials(link)
        oversized = self.file("large.txt", b"x" * 4097)
        with self.assertRaises(ValueError):
            package.api_credentials(oversized)

        command, environment = [], {}

        def fake_run(args, **kwargs):
            command.extend(args)
            environment.update(kwargs["env"])
            return ""

        args = argparse.Namespace(output=str(self.root / "out"),
                                  api_credentials_file=str(credentials))
        with patch.object(package, "SDK", str(self.root)), \
                patch.object(package, "run", side_effect=fake_run), \
                patch("builtins.print") as printed:
            package.build(args)
        self.assertEqual(environment["TELERUSH_API_ID"], api_id)
        self.assertEqual(environment["TELERUSH_API_HASH"], api_hash)
        self.assertNotIn(api_id, command)
        self.assertNotIn(api_hash, command)
        self.assertNotIn(api_id, repr(printed.call_args))
        self.assertNotIn(api_hash, repr(printed.call_args))
        self.assertNotIn("TELERUSH_API_ID", package.build_env(self.root))

    def test_output_exclusive_and_source_guard(self):
        output = self.root / "new"
        self.assertEqual(package.new_output(output), output.resolve())
        self.file("new/keep", b"owner")
        with self.assertRaises(FileExistsError):
            package.new_output(output)
        self.assertEqual((output / "keep").read_bytes(), b"owner")
        with self.assertRaises(ValueError):
            package.new_output(package.ROOT / "prototypes/new-release")
        with self.assertRaises(ValueError):
            package.new_output(self.root / ".cache/release")

    def test_licenses_fail_closed(self):
        with self.assertRaises(ValueError):
            package.license_files(self.root / "missing")
        empty = self.root / "licenses"
        empty.mkdir()
        with self.assertRaises(ValueError):
            package.license_files(empty)
        notice = self.file("licenses/NOTICE")
        self.assertEqual(package.license_files(empty), [notice])
        (empty / "linked").symlink_to(notice)
        with self.assertRaises(ValueError):
            package.license_files(empty)

    def test_parse_native_metadata(self):
        text = "file:\n\t/opt/lib.dylib (compatibility version 1.0.0, current version 1.2.0)\n"
        self.assertEqual(package.dependencies(text), ["/opt/lib.dylib"])
        commands = """Load command 1
          cmd LC_RPATH
      cmdsize 40
         path /private/build (offset 12)
Load command 2
          cmd LC_BUILD_VERSION
      platform 1
         minos 27.2
           sdk 27.3
"""
        self.assertEqual(package.load_commands(commands), (["/private/build"], ["27.2"]))
        with self.assertRaises(ValueError):
            package.load_commands(commands.replace("platform 1", "platform 2"))
        self.assertFalse(package.system_dependency("/usr/lib/../../opt/evil.dylib"))

    def test_dependency_resolution_cellar_and_rpath(self):
        binary = self.file("bin/main")
        crypto = self.file("cache/libcrypto.3.dylib")
        self.assertEqual(package.resolve_dependency(
            "/old/Cellar/openssl/lib/libcrypto.3.dylib", binary, binary,
            [], [crypto.parent]), crypto.resolve())
        self.assertEqual(package.resolve_dependency(
            "@rpath/libcrypto.3.dylib", binary, binary,
            ["@loader_path/../cache"], []), crypto.resolve())
        with self.assertRaises(ValueError):
            package.resolve_dependency("@rpath/missing.dylib", binary, binary, [], [])

    def test_closure_rewrites_transitive_deps_only_copies(self):
        binary = self.file("input/main")
        tdlib = self.file("input/" + package.TDLIB)
        ssl = self.file("cache/libssl.3.dylib")
        crypto = self.file("cache/libcrypto.3.dylib")
        copied = self.file("app/Contents/MacOS/main")
        frameworks = self.root / "app/Contents/Frameworks"
        frameworks.mkdir()
        graph = {
            binary.resolve(): ([], ["/old/build"], ["27.2"]),
            tdlib.resolve(): ([str(ssl)], [], ["27.2"]),
            ssl.resolve(): (["/old/Cellar/openssl/lib/libcrypto.3.dylib"], [], ["11.0"]),
            crypto.resolve(): (["/usr/lib/libSystem.B.dylib"], [], ["11.0"]),
        }
        with patch.object(package, "native_info", side_effect=lambda path: graph[path.resolve()]), \
                patch.object(package, "run", return_value="") as run:
            result = package.copy_native_closure(
                binary, tdlib, frameworks, copied, [ssl.parent])
        self.assertEqual(len(result), 3)
        for call in run.call_args_list:
            self.assertTrue(Path(call.args[0][-1]).is_relative_to(self.root / "app"))
        changes = [call.args[0] for call in run.call_args_list if "-change" in call.args[0]]
        self.assertTrue(any("@loader_path/libcrypto.3.dylib" in args for args in changes))
        for path in (binary, tdlib, ssl, crypto):
            self.assertEqual(path.read_bytes(), b"synthetic")

    def test_native_qa_rejects_external_newer_or_wrong_arch(self):
        native = self.file("app/Contents/MacOS/main")
        app = self.root / "app"
        for deps, versions, arch in [
            (["/opt/homebrew/lib/libssl.3.dylib"], ["27.2"], "arm64"),
            ([], ["27.3"], "arm64"),
            ([], [], "arm64"),
            ([], ["27.2"], "x86_64"),
        ]:
            with self.subTest(deps=deps, versions=versions, arch=arch), \
                    patch.object(package, "native_info", return_value=(deps, [], versions)), \
                    patch.object(package, "run", return_value=arch):
                with self.assertRaises(ValueError):
                    package.validate_native(native, app)

    def test_native_qa_rejects_embedded_private_build_paths(self):
        native = self.file("app/Contents/MacOS/main")
        app = self.root / "app"

        def run(args, **kwargs):
            if args[0] == "/usr/bin/lipo":
                return "arm64\n"
            if args[0] == "/usr/bin/strings":
                return "synthetic /T/opencode/release-temp path\n"
            if args[0] == "/usr/bin/codesign":
                return ""
            raise AssertionError(args)

        with patch.object(package, "native_info", return_value=([], [], ["27.2"])), \
                patch.object(package, "run", side_effect=run):
            with self.assertRaisesRegex(ValueError, "Private build path embedded"):
                package.validate_native(native, app)

    def test_manifest_has_relative_paths_and_hash(self):
        app = self.root / "app"
        self.file("app/Contents/MacOS/" + package.EXECUTABLE)
        self.file("app/Contents/Frameworks/" + package.TDLIB)
        with patch.object(package, "native_info", return_value=([], [], ["27.2"])):
            manifest = package.native_manifest(app)
        self.assertEqual(len(manifest), 2)
        self.assertTrue(all(not Path(item["path"]).is_absolute() for item in manifest))
        self.assertTrue(all(len(item["sha256"]) == 64 for item in manifest))
        metadata = plistlib.loads(plistlib.dumps(package.info_plist()))
        self.assertEqual(package.BUILD_BINARY, "telerush-rune")
        self.assertEqual(package.EXECUTABLE, "TeleRush")
        self.assertEqual(metadata["CFBundleExecutable"], "TeleRush")
        self.assertEqual(metadata["CFBundleIconFile"], "AppIcon")
        self.assertEqual(metadata["CFBundleIdentifier"], package.BUNDLE_ID)
        self.assertEqual(metadata["LSMinimumSystemVersion"], "27.2")
        self.assertEqual(metadata["TeleRushReleaseChannel"], "alpha")

    def test_relocated_qa_uses_only_parser_and_isolated_environment(self):
        app = self.root / "app"
        self.file("app/Contents/MacOS/" + package.EXECUTABLE)
        self.file("app/Contents/Frameworks/" + package.TDLIB)
        self.file("app/Contents/Resources/Licenses/NOTICE")
        self.file("app/Contents/Resources/AppIcon.icns", b"icns\x00\x00\x00\x08")
        self.file("app/Contents/Info.plist", plistlib.dumps(package.info_plist()))
        calls = []

        def fake_run(args, **kwargs):
            calls.append((args, kwargs))
            if "--tdlib-check" in args:
                self.assertNotEqual(Path(args[0]).parents[2], app)
                self.assertEqual(Path(args[0]), Path(args[0]).resolve())
                env = kwargs["env"]
                self.assertNotEqual(env["HOME"], str(Path.home()))
                self.assertTrue(Path(env["HOME"]).is_dir())
                self.assertTrue(Path(env["TMPDIR"]).is_dir())
                self.assertFalse(any(key.startswith("DYLD_") for key in env))
                return "TELERUSH_TDLIB_OK\n"
            return ""

        with patch.object(package, "validate_native"), patch.object(package, "run", side_effect=fake_run):
            report = package.qa_app(app)
        self.assertEqual(report["relocated_tdlib_check"], "passed")
        self.assertFalse(any("--login" in args for args, _ in calls))

    def test_missing_license_does_not_create_output(self):
        args = argparse.Namespace(
            binary=str(self.file("main")), tdlib=str(self.file(package.TDLIB)),
            licenses=str(self.root / "missing"), library_dir=[],
            output=str(self.root / "release"))
        with self.assertRaises(ValueError):
            package.package(args)
        self.assertFalse(Path(args.output).exists())

    def test_resolve_sdk_and_min_os_overrides(self):
        self.assertEqual(package.resolve_sdk(), package.SDK)
        self.assertEqual(package.resolve_sdk("/custom/MacOSX15.sdk"), "/custom/MacOSX15.sdk")
        with patch.object(package, "run", return_value="/Library/SDKs/MacOSX15.2.sdk\n") as run:
            self.assertEqual(package.resolve_sdk("auto"), "/Library/SDKs/MacOSX15.2.sdk")
        run.assert_called_once_with(["/usr/bin/xcrun", "--show-sdk-path"])

        env = package.build_env(self.root, sdk="/custom/MacOSX15.sdk", min_os="14.0")
        self.assertEqual(env["SDKROOT"], "/custom/MacOSX15.sdk")
        self.assertEqual(env["MACOSX_DEPLOYMENT_TARGET"], "14.0")
        self.assertEqual(package.info_plist(min_os="14.0")["LSMinimumSystemVersion"], "14.0")
        with self.assertRaises(ValueError):
            package.parse_version("invalid")

        native = self.file("app/Contents/MacOS/main")
        app = self.root / "app"
        with patch.object(package, "native_info", return_value=([], [], ["14.0"])), \
                patch.object(package, "run", return_value="arm64\n"):
            package.validate_native(native, app, min_os="14.0")
        with patch.object(package, "native_info", return_value=([], [], ["15.0"])), \
                patch.object(package, "run", return_value="arm64\n"):
            with self.assertRaisesRegex(ValueError, "Deployment minimum exceeds 14.0"):
                package.validate_native(native, app, min_os="14.0")

    def test_create_dmg_stages_app_and_applications_symlink(self):
        app = self.root / "TeleRush.app"
        self.file("TeleRush.app/Contents/MacOS/" + package.EXECUTABLE, b"bin")
        dmg = self.root / "TeleRush-v0.1.0-alpha-arm64.dmg"
        observed = {}

        def fake_run(args, **kwargs):
            observed["args"] = [str(a) for a in args]
            stage = Path(args[args.index("-srcfolder") + 1])
            observed["has_app"] = (stage / "TeleRush.app/Contents/MacOS/TeleRush").is_file()
            apps_link = stage / "Applications"
            observed["has_link"] = apps_link.is_symlink() and os.readlink(apps_link) == "/Applications"
            dmg.write_bytes(b"synthetic-dmg")
            return ""

        with patch.object(package, "run", side_effect=fake_run):
            result = package.create_dmg(app, dmg)
        self.assertEqual(result, dmg)
        self.assertTrue(observed["has_app"])
        self.assertTrue(observed["has_link"])
        self.assertEqual(observed["args"][:4], ["/usr/bin/hdiutil", "create", "-volname", "TeleRush"])
        self.assertIn("-ov", observed["args"])
        self.assertEqual(observed["args"][observed["args"].index("-format") + 1], "UDZO")
        self.assertEqual(observed["args"][-1], str(dmg))

    def test_missing_or_invalid_icon_fails_closed(self):
        missing_args = argparse.Namespace(
            binary=str(self.file("main")), tdlib=str(self.file(package.TDLIB)),
            licenses=str(self.file("licenses/NOTICE").parent),
            icon=str(self.root / "missing.icns"), library_dir=[],
            output=str(self.root / "release-missing-icon"))
        with self.assertRaises(ValueError):
            package.package(missing_args)
        self.assertFalse(Path(missing_args.output).exists())

        bad_icon = self.file("bad.icns", b"not-an-icns")
        bad_args = argparse.Namespace(
            binary=str(self.file("main2")), tdlib=str(self.file("td2/" + package.TDLIB)),
            licenses=str(self.root / "licenses"),
            icon=str(bad_icon), library_dir=[],
            output=str(self.root / "release-bad-icon"))
        with self.assertRaises(ValueError):
            package.package(bad_args)
        self.assertFalse(Path(bad_args.output).exists())

    def test_package_with_dmg_records_both_artifacts_in_checksums_and_manifest(self):
        import json
        binary = self.file("in/telerush-rune", b"bin")
        tdlib = self.file("in/libtdjson.dylib", b"tdlib")
        self.file("licenses/NOTICE", b"license-text")
        out_dir = self.root / "pkg-out"

        def fake_run(args, **kwargs):
            cmd = [str(a) for a in args]
            if cmd[0] == "/usr/bin/ditto":
                Path(cmd[-1]).write_bytes(b"synthetic-zip")
            elif cmd[0] == "/usr/bin/hdiutil":
                Path(cmd[-1]).write_bytes(b"synthetic-dmg")
            return ""

        args = argparse.Namespace(
            binary=str(binary), tdlib=str(tdlib),
            licenses=str(self.root / "licenses"), library_dir=[],
            icon=str(self.file("in/AppIcon.icns", b"icns\x00\x00\x00\x08")),
            output=str(out_dir), sdk="/Library/SDKs/MacOSX15.sdk",
            min_os="14.0", tag="v0.1.0-alpha", dmg=True)
        with patch.object(package, "copy_native_closure", return_value=[]), \
                patch.object(package, "qa_app", return_value={"relocated_tdlib_check": "passed"}), \
                patch.object(package, "native_manifest", return_value=[]), \
                patch.object(package, "run", side_effect=fake_run), \
                patch("builtins.print"):
            package.package(args)

        zip_name = "TeleRush-v0.1.0-alpha-arm64.zip"
        dmg_name = "TeleRush-v0.1.0-alpha-arm64.dmg"
        checksums = (out_dir / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(len(checksums), 2)
        self.assertTrue(any(line.endswith(f"  {zip_name}") for line in checksums))
        self.assertTrue(any(line.endswith(f"  {dmg_name}") for line in checksums))
        manifest = json.loads((out_dir / "manifest.json").read_text())
        self.assertEqual(manifest["minimum_os"], "14.0")
        self.assertEqual(manifest["sdk"], "MacOSX15.sdk")
        self.assertTrue((out_dir / "TeleRush.app/Contents/Resources/AppIcon.icns").is_file())
        self.assertEqual(manifest["icon"]["path"], "Contents/Resources/AppIcon.icns")
        self.assertEqual(len(manifest["icon"]["sha256"]), 64)
        self.assertEqual([item["path"] for item in manifest["artifacts"]], [zip_name, dmg_name])


if __name__ == "__main__":
    unittest.main()
