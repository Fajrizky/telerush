#!/usr/bin/env python3
"""Offline, local-only Apple Silicon alpha packaging. No downloads or login.

build --output NEW_DIR
package --binary FILE --tdlib FILE --library-dir DIR --licenses DIR --output NEW_DIR
qa --app PATH/TeleRush.app

Outputs are never overwritten. Signing is ad-hoc, not Developer ID/notarization.
License completeness and minimum-OS runtime compatibility require human review.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import plistlib
import re
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
SDK = "/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX27.3.sdk"
MIN_OS = "27.2"
TDLIB = "libtdjson.1.8.72.dylib"
BUNDLE_ID = "io.github.fajrizky.telerush"
BUILD_BINARY = "telerush-rune"
EXECUTABLE = "TeleRush"
ICON_NAME = "AppIcon"
DEFAULT_ICON = ROOT / "docs/branding/AppIcon.icns"


def run(args, *, env=None, cwd=None):
    return subprocess.run(
        [str(arg) for arg in args], check=True, text=True,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, cwd=cwd,
        timeout=1800,
    ).stdout


def clean_env():
    return {key: value for key, value in os.environ.items()
            if not key.startswith(("DYLD_", "LD_"))
            and key not in ("TELERUSH_TDLIB_PATH",)}


def new_output(path):
    path = Path(path).expanduser().absolute()
    resolved = path.resolve()
    if resolved.is_relative_to(ROOT) and not resolved.is_relative_to(ROOT / "dist"):
        raise ValueError("Output must be outside sources/cache, or inside dist/")
    if any(part in (".cache", "target") for part in resolved.parts):
        raise ValueError("Output must not be inside an existing build/cache tree")
    # mkdir without exist_ok is the overwrite guard, including symlinks.
    path.mkdir(parents=True, exist_ok=False)
    return path.resolve()


def build_command(output):
    return ["cargo", "build", "--offline", "--locked", "--release",
            "--target", "aarch64-apple-darwin", "--manifest-path",
            str(ROOT / "prototypes/rune/Cargo.toml"),
            "--target-dir", str(output / "target")]


def api_credentials(path):
    """Read explicit local credentials without exposing them in diagnostics."""
    source = Path(path)
    try:
        metadata = source.lstat()
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_size > 4096:
            raise ValueError("Invalid API credentials file")
        text = source.read_text(encoding="ascii")
    except (OSError, UnicodeError):
        raise ValueError("Invalid API credentials file") from None

    ids, hashes = [], []
    recognized = {"api_id": "id", "telerush_api_id": "id",
                  "api_hash": "hash", "telerush_api_hash": "hash"}
    for token in re.findall(r"\S+", text):
        if "=" in token:
            label, value = token.split("=", 1)
            kind = recognized.get(label.lower())
            if kind is None:
                continue
            if kind == "id":
                ids.append(value)
            else:
                hashes.append(value)
        elif re.fullmatch(r"[0-9]+", token):
            ids.append(token)
        elif re.fullmatch(r"[0-9A-Fa-f]{32}", token):
            hashes.append(token)
    if len(ids) != 1 or len(hashes) != 1:
        raise ValueError("Invalid API credentials file")
    try:
        api_id = int(ids[0], 10)
    except ValueError:
        raise ValueError("Invalid API credentials file") from None
    if not 1 <= api_id <= 2**31 - 1 or not re.fullmatch(r"[0-9A-Fa-f]{32}", hashes[0]):
        raise ValueError("Invalid API credentials file")
    return str(api_id), hashes[0]


def parse_version(text):
    if not isinstance(text, str) or not re.fullmatch(r"\d+\.\d+(?:\.\d+)?", text):
        raise ValueError(f"Invalid macOS version: {text}")
    parts = tuple(int(part) for part in text.split("."))
    return (parts + (0,))[:3]


def resolve_sdk(sdk=None):
    if sdk is None:
        return SDK
    if sdk == "auto":
        resolved = run(["/usr/bin/xcrun", "--show-sdk-path"]).strip()
        if not resolved:
            raise ValueError("xcrun did not return an SDK path")
        return resolved
    return sdk


def release_tag(tag=None):
    value = "0.1.0-alpha" if tag is None else tag
    if not re.fullmatch(r"[A-Za-z0-9._-]+", value):
        raise ValueError(f"Invalid release tag: {value}")
    return value


def build_env(output, credentials=None, *, sdk=None, min_os=None):
    sdk_path = SDK if sdk is None else sdk
    target_os = MIN_OS if min_os is None else min_os
    parse_version(target_os)
    env = clean_env()
    env.pop("RUSTFLAGS", None)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([
        "--remap-path-prefix", f"{ROOT}=/telerush",
        "--remap-path-prefix", f"{Path.home()}=/home/build",
        "--remap-path-prefix", f"{output}=/build",
    ])
    env.update(SDKROOT=sdk_path, MACOSX_DEPLOYMENT_TARGET=target_os,
               CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0",
               TELERUSH_TDLIB_DEV_ROOT="")
    if credentials is not None:
        env["TELERUSH_API_ID"], env["TELERUSH_API_HASH"] = credentials
    return env


def build(args):
    credentials = (api_credentials(args.api_credentials_file)
                   if getattr(args, "api_credentials_file", None) else None)
    sdk = resolve_sdk(getattr(args, "sdk", None))
    min_os = getattr(args, "min_os", None) or MIN_OS
    parse_version(min_os)
    if not Path(sdk).is_dir():
        raise ValueError(f"Required SDK not found: {sdk}")
    output = new_output(args.output)
    run(build_command(output),
        env=build_env(output, credentials, sdk=sdk, min_os=min_os), cwd=ROOT)
    binary = output / "target/aarch64-apple-darwin/release" / BUILD_BINARY
    print(binary)


def dependencies(text):
    result = []
    for line in text.splitlines()[1:]:
        match = re.match(r"\s+(.+?) \(compatibility version ", line)
        if match:
            result.append(match.group(1))
    return result


def load_commands(text):
    """Extract rpaths and macOS minimum versions from otool -l."""
    rpaths, versions = [], []
    for block in re.split(r"Load command \d+\n", text):
        if re.search(r"\bcmd LC_RPATH\b", block):
            match = re.search(r"\n\s*path (.+?) \(offset \d+\)", block)
            if match:
                rpaths.append(match.group(1))
        if re.search(r"\bcmd LC_BUILD_VERSION\b", block):
            platform = re.search(r"\n\s*platform (\S+)", block)
            minimum = re.search(r"\n\s*minos (\S+)", block)
            if not platform or platform.group(1) not in ("1", "MACOS", "macos"):
                raise ValueError("Non-macOS native platform")
            if minimum:
                versions.append(minimum.group(1))
        if re.search(r"\bcmd LC_VERSION_MIN_MACOSX\b", block):
            minimum = re.search(r"\n\s*version (\S+)", block)
            if minimum:
                versions.append(minimum.group(1))
    return rpaths, versions


def system_dependency(name):
    return (name.startswith("/usr/lib/") or
            name.startswith("/System/Library/")) and ".." not in Path(name).parts


def native_info(path):
    deps = dependencies(run(["/usr/bin/otool", "-L", path]))
    # A dylib's install ID is listed by -L but is not a dependency.
    if path.suffix == ".dylib":
        lines = run(["/usr/bin/otool", "-D", path]).splitlines()
        if len(lines) > 1:
            deps = [dep for dep in deps if dep != lines[1].strip()]
    rpaths, minimums = load_commands(run(["/usr/bin/otool", "-l", path]))
    return deps, rpaths, minimums


def resolve_dependency(name, source, executable, rpaths, library_dirs):
    candidates = []
    if name.startswith("/"):
        candidates.append(Path(name))
    elif name.startswith("@loader_path/"):
        candidates.append(source.parent / name[len("@loader_path/"):])
    elif name.startswith("@executable_path/"):
        candidates.append(executable.parent / name[len("@executable_path/"):])
    elif name.startswith("@rpath/"):
        suffix = name[len("@rpath/"):]
        for rpath in rpaths:
            expanded = rpath.replace("@loader_path", str(source.parent))
            expanded = expanded.replace("@executable_path", str(executable.parent))
            if expanded.startswith("/"):
                candidates.append(Path(expanded) / suffix)
        candidates.extend(directory / suffix for directory in library_dirs)
    else:
        raise ValueError(f"Unsupported native dependency: {name}")
    # Cached installations can have stale Cellar paths; explicit directories
    # are the only fallback. QA verifies the copied closure, never the cache.
    candidates.extend(directory / Path(name).name for directory in library_dirs)
    for candidate in candidates:
        if candidate.is_file():
            return candidate.resolve()
    raise ValueError(f"Missing cached native dependency: {name}")


def copy_native_closure(binary, tdlib, frameworks, copied_binary, library_dirs):
    sources = {}
    destinations = {}
    pending = []

    def add(source, name):
        source = source.resolve()
        if name in sources and sources[name] != source:
            raise ValueError(f"Conflicting native library basename: {name}")
        if name not in sources:
            if source.suffix != ".dylib":
                raise ValueError(f"Unsupported non-dylib native dependency: {name}")
            sources[name] = source
            destination = frameworks / name
            shutil.copyfile(source, destination)
            destination.chmod(0o755)
            destinations[name] = destination
            pending.append((source, destination, False))
        return name

    add(tdlib, TDLIB)
    pending.append((binary, copied_binary, True))
    while pending:
        source, destination, is_executable = pending.pop()
        deps, rpaths, _ = native_info(source)
        for dep in deps:
            if system_dependency(dep):
                continue
            resolved = resolve_dependency(dep, source, binary, rpaths, library_dirs)
            name = add(resolved, Path(dep).name)
            prefix = "@executable_path/../Frameworks/" if is_executable else "@loader_path/"
            run(["/usr/bin/install_name_tool", "-change", dep, prefix + name, destination])
        for rpath in dict.fromkeys(rpaths):
            run(["/usr/bin/install_name_tool", "-delete_rpath", rpath, destination])
        if not is_executable:
            run(["/usr/bin/install_name_tool", "-id",
                 "@rpath/" + destination.name, destination])
    return sorted(destinations.values())


def license_files(directory):
    if not directory.is_dir() or directory.is_symlink():
        raise ValueError("--licenses must be a real, populated directory")
    files = []
    for path in directory.rglob("*"):
        if path.is_symlink() or not (path.is_file() or path.is_dir()):
            raise ValueError("License inputs must be regular files/directories, not links")
        if path.is_file():
            if not path.stat().st_size:
                raise ValueError("Empty license input")
            files.append(path)
    if not files:
        raise ValueError("No license inputs; packaging fails closed")
    return sorted(files)


def validate_icon(path):
    path = Path(path)
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Invalid app icon: {path}")
    with path.open("rb") as stream:
        header = stream.read(4)
    if header != b"icns":
        raise ValueError(f"Invalid .icns header in app icon: {path}")
    return path


def info_plist(min_os=None):
    target_os = MIN_OS if min_os is None else min_os
    parse_version(target_os)
    return {
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleName": "TeleRush",
        "CFBundleDisplayName": "TeleRush",
        "CFBundleExecutable": EXECUTABLE,
        "CFBundleIconFile": ICON_NAME,
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": "0.1.0",
        "CFBundleVersion": "1",
        "LSMinimumSystemVersion": target_os,
        "LSArchitecturePriority": ["arm64"],
        "NSHighResolutionCapable": True,
        "TeleRushReleaseChannel": "alpha",
        "TeleRushSigning": "local ad-hoc; not notarized",
    }


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def native_manifest(app):
    paths = [app / "Contents/MacOS" / EXECUTABLE]
    paths += sorted((app / "Contents/Frameworks").glob("*.dylib"))
    return [{"path": str(path.relative_to(app)), "sha256": digest(path),
             "dependencies": native_info(path)[0]} for path in paths]


def validate_native(path, app, *, min_os=None):
    target_os = MIN_OS if min_os is None else min_os
    max_version = parse_version(target_os)
    arch = run(["/usr/bin/lipo", "-archs", path]).strip().split()
    if arch != ["arm64"]:
        raise ValueError(f"Expected arm64-only native file: {path.name}")
    embedded = run(["/usr/bin/strings", path])
    private_paths = (str(Path.home()), str(ROOT), "/Users/", "/T/opencode/")
    if any(marker and marker in embedded for marker in private_paths):
        raise ValueError(f"Private build path embedded in native file: {path.name}")
    deps, rpaths, minimums = native_info(path)
    if rpaths:
        raise ValueError(f"Unexpected residual LC_RPATH: {path.name}")
    if not minimums:
        raise ValueError(f"Missing macOS deployment metadata: {path.name}")
    for minimum in minimums:
        version = tuple(int(part) for part in minimum.split("."))
        if (version + (0, 0))[:3] > max_version:
            raise ValueError(f"Deployment minimum exceeds {target_os}: {path.name}")
    for dep in deps:
        if system_dependency(dep):
            continue
        if dep.startswith("@loader_path/"):
            resolved = path.parent / dep[len("@loader_path/"):]
        elif dep.startswith("@executable_path/"):
            resolved = app / "Contents/MacOS" / dep[len("@executable_path/"):]
        else:
            raise ValueError(f"External/unresolved native dependency: {dep}")
        resolved = resolved.resolve()
        if not resolved.is_relative_to((app / "Contents/Frameworks").resolve()):
            raise ValueError(f"Native dependency escapes Frameworks: {dep}")
        if not resolved.is_file():
            raise ValueError(f"Missing bundled native dependency: {dep}")
    run(["/usr/bin/codesign", "--verify", "--strict", path])


def qa_app(app, *, min_os=None):
    target_os = MIN_OS if min_os is None else min_os
    parse_version(target_os)
    app = app.resolve()
    for path in app.rglob("*"):
        if path.is_symlink():
            raise ValueError("Bundle must not contain symlinks")
    with (app / "Contents/Info.plist").open("rb") as stream:
        metadata = plistlib.load(stream)
    for key, value in info_plist(min_os=target_os).items():
        if metadata.get(key) != value:
            raise ValueError(f"Unexpected Info.plist value: {key}")
    license_files(app / "Contents/Resources/Licenses")
    validate_icon(app / "Contents/Resources" / f"{ICON_NAME}.icns")
    frameworks = app / "Contents/Frameworks"
    if not (frameworks / TDLIB).is_file():
        raise ValueError("Missing fixed TDLib loader filename")
    binaries = [app / "Contents/MacOS" / EXECUTABLE] + sorted(frameworks.iterdir())
    for path in binaries:
        if not path.is_file():
            raise ValueError("Unexpected native bundle directory")
        validate_native(path, app, min_os=target_os)
    run(["/usr/bin/codesign", "--verify", "--deep", "--strict", app])
    # Copy to an unrelated location; do not execute in-place or inherit any
    # dynamic-loader overrides. Only this owned temporary tree is cleaned up.
    with tempfile.TemporaryDirectory(prefix="telerush-release-qa-") as temporary:
        # macOS may spell TMPDIR as /var/... while its canonical path is
        # /private/var/... . The loader deliberately rejects noncanonical
        # executable paths, so invoke the relocated copy through its real path.
        isolated = Path(temporary).resolve()
        relocated = isolated / "relocated/TeleRush.app"
        shutil.copytree(app, relocated)
        home, tmp = isolated / "home", isolated / "tmp"
        home.mkdir()
        tmp.mkdir()
        env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
               "HOME": str(home), "TMPDIR": str(tmp),
               "CFFIXED_USER_HOME": str(home), "LANG": "C"}
        result = run([relocated / "Contents/MacOS" / EXECUTABLE, "--tdlib-check"],
                     env=env, cwd=isolated)
        if "TELERUSH_TDLIB_OK" not in result.splitlines():
            raise ValueError("Relocated offline parser check did not report success")
    return {"native_files": len(binaries), "relocated_tdlib_check": "passed",
            "signature": "verified locally; not notarization",
            "minimum_os_runtime": "not tested"}


def create_dmg(app_path, dmg_path):
    app_path = Path(app_path).resolve(strict=True)
    if not app_path.is_dir() or app_path.suffix != ".app":
        raise ValueError(f"Expected .app bundle directory: {app_path}")
    dmg_path = Path(dmg_path)
    with tempfile.TemporaryDirectory(prefix="telerush-dmg-stage-") as temporary:
        staging = Path(temporary)
        shutil.copytree(app_path, staging / app_path.name)
        (staging / "Applications").symlink_to("/Applications")
        run([
            "/usr/bin/hdiutil", "create",
            "-volname", "TeleRush",
            "-srcfolder", staging,
            "-ov",
            "-format", "UDZO",
            dmg_path,
        ])
    return dmg_path


def package(args):
    binary = Path(args.binary).resolve(strict=True)
    tdlib = Path(args.tdlib).resolve(strict=True)
    licenses = Path(args.licenses).absolute()
    files = license_files(licenses)
    icon = validate_icon(Path(getattr(args, "icon", None) or DEFAULT_ICON).absolute())
    library_dirs = [Path(path).resolve(strict=True) for path in args.library_dir]
    sdk = resolve_sdk(getattr(args, "sdk", None))
    min_os = getattr(args, "min_os", None) or MIN_OS
    parse_version(min_os)
    tag = release_tag(getattr(args, "tag", None))
    build_dmg = bool(getattr(args, "dmg", False))
    output = new_output(args.output)
    app = output / "TeleRush.app"
    macos = app / "Contents/MacOS"
    frameworks = app / "Contents/Frameworks"
    resources = app / "Contents/Resources"
    notices = resources / "Licenses"
    for directory in (macos, frameworks, notices):
        directory.mkdir(parents=True)
    copied_icon = resources / f"{ICON_NAME}.icns"
    shutil.copyfile(icon, copied_icon)
    copied_binary = macos / EXECUTABLE
    shutil.copyfile(binary, copied_binary)
    copied_binary.chmod(0o755)
    for source in files:
        target = notices / source.relative_to(licenses)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    with (app / "Contents/Info.plist").open("wb") as stream:
        plistlib.dump(info_plist(min_os=min_os), stream, sort_keys=True)
    libraries = copy_native_closure(binary, tdlib, frameworks, copied_binary, library_dirs)
    for library in libraries:
        run(["/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", library])
    run(["/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", app])
    qa = qa_app(app, min_os=min_os)
    archive = output / f"TeleRush-{tag}-arm64.zip"
    run(["/usr/bin/ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", app, archive])
    artifacts = [{"path": archive.name, "sha256": digest(archive)}]
    if build_dmg:
        dmg = output / f"TeleRush-{tag}-arm64.dmg"
        create_dmg(app, dmg)
        artifacts.append({"path": dmg.name, "sha256": digest(dmg)})
    manifest = {"schema": 1, "bundle_id": BUNDLE_ID, "channel": "alpha",
                "minimum_os": min_os, "sdk": Path(sdk).name, "qa": qa,
                "icon": {"path": str(copied_icon.relative_to(app)),
                         "sha256": digest(copied_icon)},
                "artifacts": artifacts,
                "native": native_manifest(app),
                "licenses": [{"path": str(path.relative_to(notices)), "sha256": digest(path)}
                             for path in sorted(notices.rglob("*")) if path.is_file()]}
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    checksums = "".join(f"{item['sha256']}  {item['path']}\n" for item in artifacts)
    (output / "SHA256SUMS").write_text(checksums)
    print(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    build_parser = commands.add_parser("build")
    build_parser.add_argument("--output", required=True)
    build_parser.add_argument("--api-credentials-file")
    build_parser.add_argument("--sdk")
    build_parser.add_argument("--min-os")
    build_parser.set_defaults(action=build)
    package_parser = commands.add_parser("package")
    for name in ("binary", "tdlib", "licenses", "output"):
        package_parser.add_argument("--" + name, required=True)
    package_parser.add_argument("--library-dir", action="append", default=[])
    package_parser.add_argument("--icon", default=str(DEFAULT_ICON))
    package_parser.add_argument("--sdk")
    package_parser.add_argument("--min-os")
    package_parser.add_argument("--tag")
    package_parser.add_argument("--dmg", action="store_true")
    package_parser.set_defaults(action=package)
    qa_parser = commands.add_parser("qa")
    qa_parser.add_argument("--app", required=True)
    qa_parser.add_argument("--min-os")
    qa_parser.set_defaults(
        action=lambda args: print(json.dumps(
            qa_app(Path(args.app), min_os=args.min_os), indent=2))
    )
    args = parser.parse_args()
    try:
        args.action(args)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f"release error: {error}\n")


if __name__ == "__main__":
    main()
