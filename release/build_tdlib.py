#!/usr/bin/env python3
"""Build the already-cached TDLib source locally, without downloading inputs."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "native/tdlib/.cache/td-1.8.72"
OPENSSL = Path("/opt/homebrew/opt/openssl@3")
OPENSSL_CELLAR = Path("/opt/homebrew/Cellar/openssl@3")
DEFAULT_CMAKE = Path("/opt/homebrew/opt/cmake/bin/cmake")
MIN_OS = "27.2"
PRIVATE_MARKERS = ("/Users/", "/private/var/", "/T/opencode/")


def discover(cmake=None, openssl=None, gperf=None):
    cmake = Path(cmake) if cmake else DEFAULT_CMAKE
    openssl = Path(openssl) if openssl else OPENSSL
    gperf = gperf or shutil.which("gperf")
    if not SOURCE.is_dir() or SOURCE.is_symlink():
        raise ValueError("Cached TDLib source is unavailable")
    if not cmake.is_file() or not os.access(cmake, os.X_OK):
        raise ValueError("Required local CMake is unavailable")
    if openssl.is_symlink():
        resolved_openssl = openssl.resolve()
        cellar = OPENSSL_CELLAR.resolve()
        if (openssl != OPENSSL or not resolved_openssl.is_relative_to(cellar)
                or resolved_openssl == cellar):
            raise ValueError("Required local OpenSSL is unavailable")
        openssl = resolved_openssl
    if not openssl.is_dir():
        raise ValueError("Required local OpenSSL is unavailable")
    if not gperf or not Path(gperf).is_file() or not os.access(gperf, os.X_OK):
        raise ValueError("Required local gperf is unavailable")
    return cmake.resolve(), openssl.resolve(), Path(gperf).resolve()


def create_output(path):
    output = Path(path).expanduser().absolute()
    if output.exists() or output.is_symlink():
        raise ValueError("Output must be a new directory")
    output.mkdir(parents=True, exist_ok=False)
    return output.resolve()


def run_logged(command, *, output, env, name):
    log = output / "logs" / f"{name}.log"
    log.parent.mkdir(exist_ok=True)
    try:
        with log.open("wb") as stream:
            subprocess.run(command, check=True, stdout=stream, stderr=subprocess.STDOUT,
                           env=env, cwd=ROOT)
    except (OSError, subprocess.SubprocessError):
        raise ValueError("TDLib build command failed; inspect its private local log") from None


def verify(library):
    build_dir = library.parent.resolve()
    if library.is_symlink():
        try:
            resolved = library.resolve(strict=True)
        except OSError:
            raise ValueError("TDLib build produced an invalid library link") from None
        if not resolved.is_relative_to(build_dir) or not resolved.is_file():
            raise ValueError("TDLib build produced an invalid library link")
        library = resolved
    if not library.is_file():
        raise ValueError("TDLib build did not produce the expected library")
    # Native inspection tools are optional; when present, reject obvious
    # architecture, deployment-target, or private-path contamination.
    lipo, otool, strings = (shutil.which(name) for name in ("lipo", "otool", "strings"))
    if lipo:
        try:
            arch = subprocess.run([lipo, "-archs", str(library)], check=True,
                                  capture_output=True, text=True).stdout.split()
        except (OSError, subprocess.SubprocessError):
            raise ValueError("Could not inspect TDLib architecture") from None
        if arch != ["arm64"]:
            raise ValueError("TDLib output is not arm64-only")
    if otool:
        try:
            metadata = subprocess.run([otool, "-l", str(library)], check=True,
                                      capture_output=True, text=True).stdout
        except (OSError, subprocess.SubprocessError):
            raise ValueError("Could not inspect TDLib deployment metadata") from None
        if "LC_BUILD_VERSION" not in metadata and "LC_VERSION_MIN_MACOSX" not in metadata:
            raise ValueError("TDLib output has no macOS deployment metadata")
        for line in metadata.splitlines():
            if line.strip().startswith("minos "):
                version = tuple(int(part) for part in line.split()[1].split("."))
                if (version + (0, 0))[:3] > (27, 2, 0):
                    raise ValueError("TDLib deployment target exceeds 27.2")
    if strings:
        try:
            content = subprocess.run([strings, str(library)], check=True,
                                     capture_output=True, text=True).stdout
        except (OSError, subprocess.SubprocessError):
            raise ValueError("Could not inspect TDLib for private build paths") from None
        if any(marker in content for marker in (str(Path.home()), str(ROOT), *PRIVATE_MARKERS)):
            raise ValueError("TDLib output contains a private build path")
    return library


def build(output_path, *, cmake=None, openssl=None, gperf=None):
    cmake, openssl, gperf = discover(cmake, openssl, gperf)
    output = create_output(output_path)
    build_dir = output / "build"
    env = {key: value for key, value in os.environ.items()
           if not key.startswith(("DYLD_", "LD_"))}
    flags = (f"-ffile-prefix-map={Path.home()}=/home/build "
             f"-fdebug-prefix-map={Path.home()}=/home/build "
             f"-ffile-prefix-map={output}=/build "
             f"-fdebug-prefix-map={output}=/build")
    env.update(MACOSX_DEPLOYMENT_TARGET=MIN_OS)
    run_logged([cmake, "-S", SOURCE, "-B", build_dir, "-G", "Unix Makefiles",
                "-DCMAKE_OSX_ARCHITECTURES=arm64", "-DCMAKE_BUILD_TYPE=Release",
                f"-DCMAKE_OSX_DEPLOYMENT_TARGET={MIN_OS}",
                f"-DCMAKE_C_FLAGS={flags}", f"-DCMAKE_CXX_FLAGS={flags}",
                f"-DOPENSSL_ROOT_DIR={openssl}", f"-DGPERF_EXECUTABLE={gperf}"],
               output=output, env=env, name="configure")
    run_logged([cmake, "--build", build_dir, "--target", "tdjson", "-j2"],
               output=output, env=env, name="build")
    library = build_dir / "libtdjson.dylib"
    return verify(library)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, help="new, dedicated output directory")
    args = parser.parse_args(argv)
    try:
        build(args.output)
    except (ValueError, OSError) as error:
        parser.exit(1, f"release error: {error}\n")
    print("TDLib build completed; output is in the requested directory.")


if __name__ == "__main__":
    main()
