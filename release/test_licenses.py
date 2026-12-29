"""Synthetic, offline tests. Never inspect real accounts, caches or credentials."""

import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import licenses


class LicenseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.cache = self.root / "cargo"
        self.source = self.cache / "registry/src/example.test/dummy-1.0.0"
        self.source.mkdir(parents=True)
        self.package = {
            "id": "registry+https://example.test#dummy@1.0.0",
            "name": "dummy", "version": "1.0.0", "license": "MIT",
            "license_file": None, "source": "registry+https://example.test",
            "manifest_path": str(self.source / "Cargo.toml"),
        }

    def put(self, relative, text="synthetic license text\n"):
        path = self.source / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def evidence(self):
        return licenses.package_evidence(self.package, self.root, self.cache)

    def test_collect_notices_fonts_hashes_and_no_private_paths(self):
        self.put("LICENSE")
        self.put("vendor/THIRD_PARTY_NOTICES.md")
        self.put("assets/OFL.txt", "SIL OPEN FONT LICENSE Version 1.1\n")
        self.put("assets/font.ttf", "not copied")
        self.put("src/main.rs", "not copied")
        output = self.root / "new-output"
        manifest = licenses.write_bundle(output, [self.evidence()])
        package = manifest["packages"][0]
        self.assertEqual(package["spdx"], "MIT")
        self.assertEqual(package["embedded_fonts"], ["assets/font.ttf"])
        self.assertEqual(len(package["license_files"]), 3)
        for entry in package["license_files"]:
            self.assertEqual(entry["sha256"],
                             hashlib.sha256((output / entry["path"]).read_bytes()).hexdigest())
            self.assertFalse(Path(entry["path"]).is_absolute())
        self.assertNotIn(str(self.root), json.dumps(manifest))
        self.assertFalse(list(output.rglob("*.ttf")))
        self.assertFalse(list(output.rglob("*.rs")))

    def test_missing_license_fails_even_with_spdx_or_notice(self):
        self.put("NOTICE")
        with self.assertRaisesRegex(licenses.LicenseError, "missing package license"):
            self.evidence()

    def test_missing_font_license_fails(self):
        self.put("LICENSE")
        self.put("assets/font.otf")
        with self.assertRaisesRegex(licenses.LicenseError, "embedded font"):
            self.evidence()

    def test_test_fixture_font_does_not_require_embedded_license(self):
        self.put("LICENSE")
        self.put("tests/coretext/Inter-Bold-subset.ttf", "fixture font")
        record, files = self.evidence()
        self.assertEqual(record["embedded_fonts"], [])
        self.assertEqual(files, [("LICENSE", b"synthetic license text\n")])

    def test_walk_skips_symlinks_hidden_build_and_source(self):
        self.put("LICENSE")
        self.put("target/LICENSE")
        self.put(".private/LICENSE")
        self.put("build/LICENSE")
        external = self.root / "outside"
        external.mkdir()
        (external / "LICENSE").write_text("not copied")
        (self.source / "linked").symlink_to(external, target_is_directory=True)
        (self.source / "LICENSE-LINK").symlink_to(external / "LICENSE")
        self.assertEqual([name for name, _ in self.evidence()[1]], ["LICENSE"])

    def test_explicit_symlink_and_escape_rejected(self):
        self.put("LICENSE")
        (self.source / "linked.txt").symlink_to(self.source / "LICENSE")
        for name in ("linked.txt", "../other/LICENSE"):
            self.package["license_file"] = name
            with self.assertRaises(licenses.LicenseError):
                self.evidence()

    def test_empty_binary_oversized_license_rejected(self):
        path = self.put("LICENSE")
        for data in (b"", b"\0binary", b"x" * (licenses.MAX_TEXT + 1)):
            path.write_bytes(data)
            with self.assertRaises(licenses.LicenseError):
                self.evidence()

    def test_existing_output_not_modified(self):
        self.put("LICENSE")
        output = self.root / "exists"
        output.mkdir()
        marker = output / "keep"
        marker.write_text("preserve")
        with self.assertRaises(licenses.LicenseError):
            licenses.write_bundle(output, [self.evidence()])
        self.assertEqual(marker.read_text(), "preserve")
        with patch.object(licenses, "cargo") as cargo:
            with self.assertRaises(licenses.LicenseError):
                licenses.generate(output)
            cargo.assert_not_called()

    def test_dangling_output_symlink_rejected(self):
        output = self.root / "link"
        output.symlink_to(self.root / "missing")
        with self.assertRaises(licenses.LicenseError):
            licenses.write_bundle(output, [])

    def test_tree_filters_and_deduplicates_metadata(self):
        other = dict(self.package, name="unused", id="unused")
        result = licenses.selected_packages(
            {"packages": [self.package, other]}, "dummy v1.0.0\ndummy v1.0.0 (*)\n")
        self.assertEqual(result, [self.package])
        with self.assertRaises(licenses.LicenseError):
            licenses.selected_packages({"packages": [self.package, dict(self.package)]},
                                       "dummy v1.0.0")

    def test_git_workspace_license_and_package_notice(self):
        self.source = self.cache / "git/checkouts/example/abc/crates/dummy"
        self.source.mkdir(parents=True)
        boundary = self.source.parent.parent
        (boundary / "LICENSE").write_text("workspace license")
        (boundary / "THIRD_PARTY_NOTICES.md").write_text("workspace notice")
        self.put("NOTICE.txt")
        self.package.update(source="git+https://example.test/repo#abc",
                            manifest_path=str(self.source / "Cargo.toml"))
        files = dict(self.evidence()[1])
        self.assertEqual(set(files), {"LICENSE", "THIRD_PARTY_NOTICES.md",
                                     "crates/dummy/NOTICE.txt"})

    def test_local_project_license(self):
        (self.root / "LICENSE").write_text("project license")
        for rel in ("app", "fixtures", "native/tdlib"):
            path = self.root / rel
            path.mkdir(parents=True, exist_ok=True)
            self.package.update(source=None, manifest_path=str(path / "Cargo.toml"), license=None)
            record, files = self.evidence()
            self.assertEqual(record["source_id"], f"project:{rel}")
            self.assertEqual(record["spdx"], "Apache-2.0")
            self.assertEqual(files, [("LICENSE", b"project license")])

    def test_offline_locked_cargo_flags(self):
        with patch.object(licenses.subprocess, "run") as run:
            run.return_value.returncode = 0
            run.return_value.stdout = "{}"
            licenses.cargo(self.root, "metadata", ["--format-version", "1"])
            args = run.call_args.args[0]
            self.assertIn("--offline", args)
            self.assertIn("--locked", args)

    def test_linux_native_evidence_uses_only_synthetic_inputs(self):
        td = self.root / "native/tdlib/.cache/td-1.8.72"
        td.mkdir(parents=True)
        (td / "LICENSE_1_0.txt").write_text("synthetic TDLib license\n")
        doc_root = self.root / "usr/share/doc"
        copyright_file = doc_root / "openssl/copyright"
        copyright_file.parent.mkdir(parents=True)
        copyright_file.write_text("synthetic OpenSSL copyright\n")
        package_copyright = doc_root / "libssl-dev/copyright"
        package_copyright.parent.mkdir(parents=True)
        package_copyright.symlink_to(copyright_file)
        evidence = licenses.native_evidence(
            self.root, "linux", debian_copyright=package_copyright,
            package_query="3.0.13-1", debian_doc_root=doc_root)
        self.assertEqual(evidence[0][1][0][1], b"synthetic TDLib license\n")
        self.assertEqual(evidence[1][0]["source_id"], "debian:libssl-dev/3.0.13-1")
        self.assertEqual(evidence[1][1][0][0], "openssl/copyright")
        self.assertEqual(evidence[1][1][0][1], b"synthetic OpenSSL copyright\n")

    def test_linux_native_evidence_rejects_symlink_escape(self):
        doc_root = self.root / "usr/share/doc"
        package_copyright = doc_root / "libssl-dev/copyright"
        package_copyright.parent.mkdir(parents=True)
        outside = self.root / "outside/copyright"
        outside.parent.mkdir()
        outside.write_text("synthetic OpenSSL copyright\n")
        package_copyright.symlink_to(outside)
        with self.assertRaisesRegex(licenses.LicenseError, "escapes"):
            licenses.native_evidence(
                self.root, "linux", debian_copyright=package_copyright,
                package_query="3.0.13-1", debian_doc_root=doc_root)

    def test_linux_generate_passes_target_to_cargo_and_manifest(self):
        (self.root / "LICENSE").write_text("project license\n")
        (self.root / "app").mkdir(parents=True)
        package = dict(self.package, name="telerush-rune", version="0.1.0",
                       source=None, license="Apache-2.0",
                       manifest_path=str(self.root.resolve() / "app/Cargo.toml"))
        td = self.root / "native/tdlib/.cache/td-1.8.72"
        td.mkdir(parents=True)
        (td / "LICENSE_1_0.txt").write_text("synthetic TDLib license\n")
        copyright_file = self.root / "debian/copyright"
        copyright_file.parent.mkdir()
        copyright_file.write_text("synthetic OpenSSL copyright\n")
        calls = []
        def fake_cargo(root, command, extra, target=licenses.TARGET):
            calls.append((command, list(extra)))
            return json.dumps({"packages": [package]}) if command == "metadata" else "telerush-rune v0.1.0"
        output = self.root / "licenses"
        with patch.object(licenses, "cargo", side_effect=fake_cargo):
            manifest = licenses.generate(
                output, root=self.root, target="x86_64-unknown-linux-gnu",
                platform="linux", debian_copyright=copyright_file,
                package_query="3.0.13-1",
                debian_doc_root=copyright_file.parent.parent)
        self.assertEqual(manifest["target"], "x86_64-unknown-linux-gnu")
        self.assertIn("--filter-platform", calls[0][1])
        self.assertIn("x86_64-unknown-linux-gnu", calls[0][1])
        self.assertIn("x86_64-unknown-linux-gnu", calls[1][1])

    def test_windows_native_evidence_uses_synthetic_vcpkg_inputs(self):
        td = self.root / "native/tdlib/.cache/td-1.8.72"
        td.mkdir(parents=True)
        (td / "LICENSE_1_0.txt").write_text("synthetic TDLib license\n")
        vcpkg = self.root / "vcpkg"
        copyright_file = vcpkg / "installed/x64-windows/share/openssl/copyright"
        copyright_file.parent.mkdir(parents=True)
        copyright_file.write_text("synthetic OpenSSL copyright\n")
        with patch.object(licenses.subprocess, "run") as run:
            run.return_value.returncode = 0
            run.return_value.stdout = "openssl:x64-windows@3.5.10\nzlib:x64-windows@1.4\n"
            evidence = licenses.native_evidence(self.root, "windows",
                                                vcpkg_root=vcpkg)
        self.assertEqual(evidence[1][0]["version"], "3.5.10")
        self.assertEqual(evidence[1][0]["source_id"],
                         "vcpkg:openssl:x64-windows/3.5.10")
        self.assertEqual(evidence[1][1][0][1], b"synthetic OpenSSL copyright\n")

    def test_windows_native_evidence_fails_closed_without_exact_package(self):
        with patch.object(licenses.subprocess, "run") as run:
            run.return_value.returncode = 0
            run.return_value.stdout = "openssl:x64-windows\n"
            with self.assertRaises(licenses.LicenseError):
                licenses.native_evidence(self.root, "windows",
                                         vcpkg_root=self.root / "vcpkg")

    def test_windows_native_evidence_rejects_intermediate_symlink(self):
        td = self.root / "native/tdlib/.cache/td-1.8.72"
        td.mkdir(parents=True)
        (td / "LICENSE_1_0.txt").write_text("synthetic TDLib license\n")
        vcpkg = self.root / "vcpkg"
        share_parent = vcpkg / "installed/x64-windows"
        share_parent.mkdir(parents=True)
        outside = self.root / "outside-share/openssl"
        outside.mkdir(parents=True)
        (outside / "copyright").write_text("synthetic OpenSSL copyright\n")
        (share_parent / "share").symlink_to(outside.parent, target_is_directory=True)
        with patch.object(licenses.subprocess, "run") as run:
            run.return_value.returncode = 0
            run.return_value.stdout = "openssl:x64-windows 3.5.2#1\n"
            with self.assertRaisesRegex(licenses.LicenseError, "symlink"):
                licenses.native_evidence(self.root, "windows", vcpkg_root=vcpkg)

    def test_private_manifest_rejected_before_output(self):
        output = self.root / "new"
        evidence = [({"name": "dummy", "source_id": "/Users/private/cache"},
                     [("LICENSE", b"license")])]
        with self.assertRaises(licenses.LicenseError):
            licenses.write_bundle(output, evidence)
        self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
