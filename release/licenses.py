#!/usr/bin/env python3
"""Collect offline release license evidence; never infer legal clearance.

Only normal/build dependencies selected by Cargo for Apple Silicon are included.
License expressions are declarations from Cargo, not a legal interpretation.
A missing text aborts before creating the output directory.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys


TARGET = "aarch64-apple-darwin"
ROOT = Path(__file__).resolve().parents[1]
SKIP = {"target", "build", "dist", "node_modules", "__pycache__"}
MAX_TEXT = 2 * 1024 * 1024
MAX_ENTRIES = 100000
LEGAL = re.compile(r"(licen[sc]e|copying|copyright|notice|(^|[-_.])ofl($|[-_.]))", re.I)
TEXT_SUFFIXES = {"", ".txt", ".md", ".rst", ".html"}
FONTS = {".ttf", ".otf", ".woff", ".woff2", ".ttc"}


class LicenseError(Exception):
    """A safe-to-display collection failure."""


def legal_name(path):
    return bool(LEGAL.search(path.name)) and path.suffix.lower() in TEXT_SUFFIXES


def safe_relative(path, root):
    """Reject escapes and symlinks, including intermediate directory links."""
    try:
        relative = path.absolute().relative_to(root.absolute())
    except ValueError:
        raise LicenseError("license path escapes its trusted source") from None
    if ".." in relative.parts:
        raise LicenseError("license path contains parent traversal")
    current = root
    if current.is_symlink():
        raise LicenseError("trusted source root is a symlink")
    for part in relative.parts:
        current /= part
        if current.is_symlink():
            raise LicenseError("license path contains a symlink")
    return relative.as_posix()


def text_bytes(path, root):
    safe_relative(path, root)
    try:
        info = path.stat()
        if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= MAX_TEXT:
            raise LicenseError("license text is empty, oversized, or not a regular file")
        data = path.read_bytes()
        if len(data) > MAX_TEXT or b"\0" in data or not data.strip():
            raise LicenseError("invalid license text")
        data.decode("utf-8")
        return data
    except (OSError, UnicodeError):
        raise LicenseError("license text missing, unreadable, or not UTF-8") from None


def scan(root):
    """Bounded walk of a trusted package, not the entire cache or project."""
    licenses, fonts = [], []
    count = 0

    def failed(_error):
        raise LicenseError("cannot inspect dependency source directory")

    for directory, dirs, files in os.walk(root, followlinks=False, onerror=failed):
        base = Path(directory)
        count += len(dirs) + len(files)
        if count > MAX_ENTRIES:
            raise LicenseError("dependency source exceeds safe walk limit")
        dirs[:] = sorted(
            n for n in dirs if not n.startswith(".") and n not in SKIP
            and not (base / n).is_symlink()
        )
        for name in sorted(files):
            path = base / name
            if name.startswith(".") or path.is_symlink():
                continue
            in_licenses = any(p.lower() in {"licenses", "licences"}
                              for p in path.relative_to(root).parts[:-1])
            if legal_name(path) or (in_licenses and path.suffix.lower() in TEXT_SUFFIXES):
                licenses.append(path)
            elif path.suffix.lower() in FONTS:
                relative_parts = path.relative_to(root).parts[:-1]
                if not any(part.lower() in {"tests", "benches", "examples"}
                           for part in relative_parts):
                    fonts.append(path)
    return licenses, fonts


def cargo(root, command, extra, target=TARGET):
    if command in {"metadata", "tree"}:
        extra = [target if value == TARGET else value for value in extra]
    args = ["cargo", command, "--locked", "--offline", "--manifest-path",
            str(root / "prototypes/rune/Cargo.toml"), *extra]
    try:
        result = subprocess.run(args, cwd=root, capture_output=True, text=True,
                                check=False, timeout=120)
    except (OSError, subprocess.TimeoutExpired):
        raise LicenseError("offline cargo " + command + " could not run") from None
    if result.returncode:
        # Cargo diagnostics can contain local paths; do not publish them.
        missing = re.search(r"no matching package named [`']([^`']+)[`']", result.stderr)
        detail = " (missing cached package: " + missing[1] + ")" if missing else ""
        raise LicenseError("offline cargo " + command + " failed" + detail)
    return result.stdout


def selected_packages(metadata, tree):
    selected = {}
    for line in tree.splitlines():
        match = re.fullmatch(r"(\S+) v(\S+)(?: .*)?", line)
        if not match:
            raise LicenseError("unexpected cargo tree package format")
        candidates = [p for p in metadata["packages"]
                      if (p["name"], p["version"]) == match.groups()]
        if len(candidates) != 1:
            raise LicenseError("cargo tree package missing or ambiguous: " + match[1])
        selected[candidates[0]["id"]] = candidates[0]
    if not selected:
        raise LicenseError("cargo tree contains no packages")
    return sorted(selected.values(), key=lambda p: (p["name"], p["version"], p["id"]))


def trusted_source(package, root, cargo_home):
    path = Path(package["manifest_path"]).absolute().parent
    source = package.get("source")
    if source is None:
        if path not in {root / "prototypes/rune", root / "fixtures"}:
            raise LicenseError("unexpected local dependency: " + package["name"])
        safe_relative(path, root)
        return path, root, "project:" + path.relative_to(root).as_posix()
    if not source.startswith(("registry+https://", "git+https://")):
        raise LicenseError("unsupported dependency source: " + package["name"])
    cache = cargo_home / ("registry/src" if source.startswith("registry+") else "git/checkouts")
    relative = Path(safe_relative(path, cache))
    if len(relative.parts) < 2:
        raise LicenseError("unexpected cached source layout")
    boundary = cache.joinpath(*relative.parts[:2])
    return path, boundary, source


def package_evidence(package, root, cargo_home):
    path, boundary, source = trusted_source(package, root, cargo_home)
    files, fonts = scan(path)
    # Git workspace packages commonly inherit the checkout's root license.
    parent = path
    while True:
        files.extend(p for p in parent.iterdir() if p.is_file()
                     and not p.is_symlink() and legal_name(p))
        if parent == boundary:
            break
        parent = parent.parent
    declared = package.get("license_file")
    if declared:
        explicit = path / declared
        safe_relative(explicit, boundary)
        text_bytes(explicit, boundary)
        files.append(explicit)
    files = sorted(set(files))
    primary = [p for p in files if
               (p == path / declared if declared else False)
               or (p.parent in [path, *path.parents] and
                   re.search(r"licen[sc]e|copying", p.name, re.I))]
    if not primary:
        raise LicenseError("missing package license text: " + package["name"])
    # A vendor license may cover a font directory and its descendants. Do not
    # treat the crate's package license as evidence for a nested vendor asset.
    for font in fonts:
        applicable = []
        parent = font.parent
        while parent == path or path in parent.parents:
            if parent == path and font.parent != path:
                break
            applicable.extend(
                p for p in files
                if p.parent == parent
                and re.search(r"licen[sc]e|ofl|copying", p.name, re.I)
            )
            if applicable:
                break
            if parent == path:
                break
            parent = parent.parent
        if not applicable:
            raise LicenseError("missing embedded font license: " + package["name"]
                               + "/" + font.relative_to(path).as_posix())
    expression = package.get("license")
    if source.startswith("project:"):
        expression = expression or "Apache-2.0"
    return {
        "name": package["name"], "version": package["version"],
        "spdx": expression, "source_id": source,
        "embedded_fonts": [f.relative_to(path).as_posix() for f in fonts],
    }, [(safe_relative(p, boundary), text_bytes(p, boundary)) for p in files]


def native_evidence(root, platform="macos", openssl=Path("/opt/homebrew/opt/openssl@3"),
                    debian_copyright=Path("/usr/share/doc/libssl-dev/copyright"),
                    package_query=None, vcpkg_root=None,
                    debian_doc_root=Path("/usr/share/doc")):
    td = root / "native/tdlib/.cache/td-1.8.72"
    if platform == "windows":
        if vcpkg_root is None:
            raise LicenseError("vcpkg installation root is required")
        vcpkg_root = Path(vcpkg_root)
        if vcpkg_root.is_symlink():
            raise LicenseError("vcpkg installation root is a symlink")
        if package_query is None:
            try:
                result = subprocess.run(
                    ["vcpkg", "list"], cwd=vcpkg_root, capture_output=True,
                    text=True, check=False, timeout=10)
            except (OSError, subprocess.TimeoutExpired):
                raise LicenseError("cannot inspect installed vcpkg packages") from None
            if result.returncode:
                raise LicenseError("cannot inspect installed vcpkg packages")
            matches = re.findall(
                r"(?m)^openssl:x64-windows(?:@|\s+)"
                r"([0-9][0-9A-Za-z.+_~-]*(?:#[0-9]+)?)(?:\s|$)",
                result.stdout)
            if len(matches) != 1:
                raise LicenseError("cannot determine installed OpenSSL version")
            version = matches[0]
        else:
            version = package_query
        if not re.fullmatch(r"[0-9][0-9A-Za-z.+_~-]*(?:#[0-9]+)?", version):
            raise LicenseError("unexpected installed OpenSSL version")
        openssl_copyright = (vcpkg_root / "installed/x64-windows/share/openssl"
                             / "copyright")
        safe_relative(openssl_copyright, vcpkg_root)
        return [
            ({"name": "TDLib", "version": "1.8.72", "spdx": "BSL-1.0",
              "source_id": "project:native/tdlib/.cache/td-1.8.72"},
             [("LICENSE_1_0.txt", text_bytes(td / "LICENSE_1_0.txt", td))]),
            ({"name": "OpenSSL", "version": version, "spdx": "Apache-2.0",
              "source_id": "vcpkg:openssl:x64-windows/" + version},
             [("copyright", text_bytes(openssl_copyright,
                                       openssl_copyright.parent))]),
        ]
    if platform == "linux":
        if package_query is None:
            try:
                result = subprocess.run(
                    ["dpkg-query", "-W", "-f=${Version}", "libssl-dev"],
                    capture_output=True, text=True, check=False, timeout=10)
            except (OSError, subprocess.TimeoutExpired):
                raise LicenseError("cannot inspect installed libssl-dev package") from None
            if result.returncode:
                raise LicenseError("cannot inspect installed libssl-dev package")
            version = result.stdout.strip()
        else:
            version = package_query
        if not re.fullmatch(r"[0-9][0-9A-Za-z.+:~-]*", version):
            raise LicenseError("unexpected installed libssl-dev version")
        debian_copyright = Path(debian_copyright)
        debian_doc_root = Path(debian_doc_root)
        if debian_doc_root.is_symlink():
            raise LicenseError("Debian documentation root is a symlink")
        try:
            resolved_copyright = debian_copyright.resolve(strict=True)
            resolved_doc_root = debian_doc_root.resolve(strict=True)
        except OSError:
            raise LicenseError("OpenSSL copyright file is missing or unreadable") from None
        relative_copyright = safe_relative(resolved_copyright, resolved_doc_root)
        return [
            ({"name": "TDLib", "version": "1.8.72", "spdx": "BSL-1.0",
              "source_id": "project:native/tdlib/.cache/td-1.8.72"},
             [("LICENSE_1_0.txt", text_bytes(td / "LICENSE_1_0.txt", td))]),
            ({"name": "OpenSSL", "version": version, "spdx": "Apache-2.0",
              "source_id": "debian:libssl-dev/" + version},
              [(relative_copyright, text_bytes(resolved_copyright,
                                               resolved_doc_root))]),
        ]
    if platform != "macos":
        raise LicenseError("unsupported native evidence platform")
    # This one explicit Homebrew opt link is allowed. Its target must be the
    # fixed local formula's Cellar; no dependency walk follows arbitrary links.
    resolved = openssl.resolve(strict=True)
    cellar = Path("/opt/homebrew/Cellar/openssl@3")
    if resolved.parent != cellar:
        raise LicenseError("OpenSSL opt link does not resolve to its trusted Cellar")
    version = resolved.name
    if not re.fullmatch(r"[0-9][0-9A-Za-z._+-]*", version):
        raise LicenseError("unexpected OpenSSL installed version")
    return [
        ({"name": "TDLib", "version": "1.8.72", "spdx": "BSL-1.0",
          "source_id": "project:native/tdlib/.cache/td-1.8.72"},
         [("LICENSE_1_0.txt", text_bytes(td / "LICENSE_1_0.txt", td))]),
        ({"name": "OpenSSL", "version": version, "spdx": "Apache-2.0",
          "source_id": "homebrew:openssl@3/" + version,
          "resolved_source": resolved.as_posix()},
         [("LICENSE.txt", text_bytes(resolved / "LICENSE.txt", resolved))]),
    ]


def write_bundle(output, evidence, target=TARGET):
    """Validate all evidence in memory, then exclusively create a new directory."""
    output = Path(output)
    if os.path.lexists(output):
        raise LicenseError("output already exists; choose a new directory")
    manifest = {"schema_version": 1, "target": target,
                "dependency_edges": ["normal", "build"],
                "coverage": "license-text evidence; not legal clearance",
                "packages": []}
    payloads = {}
    for index, (entry, files) in enumerate(evidence):
        if not files:
            raise LicenseError("missing license text: " + entry["name"])
        record = dict(entry, license_files=[])
        for number, (source_path, data) in enumerate(files):
            if Path(source_path).is_absolute() or ".." in Path(source_path).parts:
                raise LicenseError("unsafe source-relative license path")
            relative = "texts/{:03d}/{:03d}-{}".format(index, number, Path(source_path).name)
            payloads[relative] = data
            record["license_files"].append({
                "path": relative, "source_path": source_path,
                "sha256": hashlib.sha256(data).hexdigest(),
            })
        manifest["packages"].append(record)
    encoded = json.dumps(manifest, indent=2, sort_keys=True) + "\n"
    if "/Users/" in encoded or "/home/" in encoded or "file://" in encoded:
        raise LicenseError("manifest contains a private absolute source path")
    output.mkdir()  # No parents=True; no overwrite, including empty directories.
    for relative, data in payloads.items():
        dest = output / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("xb") as handle:
            handle.write(data)
    # Write the success marker last. A failed write must not resemble a bundle.
    with (output / "manifest.json").open("x", encoding="utf-8") as handle:
        handle.write(encoded)
    return manifest


def generate(output, root=ROOT, target=TARGET, platform="macos",
             openssl=Path("/opt/homebrew/opt/openssl@3"),
             debian_copyright=Path("/usr/share/doc/libssl-dev/copyright"),
             package_query=None, vcpkg_root=None,
             debian_doc_root=Path("/usr/share/doc")):
    root = Path(root).resolve()
    if os.path.lexists(output):
        raise LicenseError("output already exists; choose a new directory")
    metadata = json.loads(cargo(root, "metadata",
                               ["--format-version", "1", "--filter-platform", target]))
    tree = cargo(root, "tree", ["--target", target, "--edges", "normal,build",
                               "--prefix", "none", "--format", "{p}"])
    packages = selected_packages(metadata, tree)
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    evidence, missing = [], []
    for package in packages:
        try:
            evidence.append(package_evidence(package, root, cargo_home))
        except LicenseError as error:
            missing.append(package["name"] + ": " + str(error))
    if missing:
        raise LicenseError("; ".join(missing))
    evidence.append((
        {"name": "TeleRush", "version": next(p["version"] for p in packages
                                           if p["name"] == "telerush-rune"),
         "spdx": "Apache-2.0", "source_id": "project:LICENSE"},
        [("LICENSE", text_bytes(root / "LICENSE", root))],
    ))
    evidence.extend(native_evidence(root, platform, openssl, debian_copyright,
                                    package_query, vcpkg_root, debian_doc_root))
    return write_bundle(output, evidence, target)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True,
                        help="new directory for manifest.json and license texts")
    parser.add_argument("--target", default=TARGET)
    parser.add_argument("--platform", choices=("macos", "linux", "windows"), default="macos")
    parser.add_argument("--vcpkg-root", type=Path)
    args = parser.parse_args(argv)
    try:
        target = args.target
        if args.platform == "windows" and target == TARGET:
            target = "x86_64-pc-windows-msvc"
        manifest = generate(args.output, target=target, platform=args.platform,
                            vcpkg_root=args.vcpkg_root)
    except LicenseError as error:
        print("License collection blocked: " + str(error), file=sys.stderr)
        return 1
    except (OSError, ValueError, KeyError, StopIteration):
        print("License collection blocked: missing or invalid local source/input",
              file=sys.stderr)
        return 1
    print("Collected license evidence for {} packages.".format(len(manifest["packages"])))
    return 0


if __name__ == "__main__":
    sys.exit(main())
