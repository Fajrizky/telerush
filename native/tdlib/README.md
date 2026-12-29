# TDLib local build and offline smoke

Use a native Apple Silicon macOS shell with Xcode Command Line Tools, Python 3,
`gperf` on PATH, CMake at `/opt/homebrew/opt/cmake/bin/cmake` and OpenSSL 3
at `/opt/homebrew/opt/openssl@3`. No installation or elevated privileges
are needed by the scripts.

From `native/tdlib`:

```sh
bash -n build.sh && bash build.sh && python3 -B smoke.py
```

The first build downloads [TDLib v1.8.72](https://github.com/tdlib/td/archive/refs/tags/v1.8.72.tar.gz).
Every run verifies SHA-256
`a985e5dff9303878abcac9262beedcdc3061e5c03bcdcc452f5545b97ab29eab`
before using the cache. On mismatch, stop and investigate the archive;
do not change the pin to match it. Extraction uses macOS bsdtar in a fresh
directory. Keep the ignored `.cache/` private and its sources unmodified;
repeat builds reuse them. For an independent rebuild use a fresh directory
containing the scripts and the same compiler, SDK and dependency versions.

CMake builds only the `tdjson` target and its dependencies (Release, arm64,
Unix Makefiles, two jobs). The local library is
`.cache/build-1.8.72/libtdjson.dylib`. Nothing is installed system-wide.

After building, disconnect and run `python3 -B smoke.py` independently.
It loads that exact local path and calls synchronous `td_execute` for
`getTextEntities` on `Hello #layang`. Success requires exactly one hashtag
at offset 6, length 7. It creates no client, session or account, needs no
credentials and makes no network requests.
