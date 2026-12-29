# Alpha packaging notes

This is an offline, local packaging workflow for an experimental, unofficial
Apple Silicon candidate. It does not publish or upload a release. The current
candidate is ad-hoc signed, not Developer ID signed, and not notarized. The
bundle and native Mach-O metadata declare macOS 27.2 as the minimum; runtime
behavior at 27.2 or on any lower OS has not been validated.

## Prerequisites and commands

Run from the repository root on Apple Silicon with Rust dependencies already
cached, TDLib source already cached, local CMake/OpenSSL/gperf, and the
packaging SDK available. These commands do not download dependencies or log in
to Telegram. Each output directory must be new; tooling refuses to overwrite
an existing output.

```sh
python3 -B release/licenses.py --output /path/to/new-license-evidence
python3 -B release/build_tdlib.py --output /path/to/new-tdlib-build
python3 -B release/package.py build \
  --api-credentials-file <private-file> \
  --output /path/to/new-build-output
python3 -B release/package.py package \
  --binary /path/to/new-build-output/target/aarch64-apple-darwin/release/telerush-rune \
  --tdlib /path/to/new-tdlib-build/build/libtdjson.dylib \
  --library-dir /opt/homebrew/opt/openssl@3/lib \
  --licenses /path/to/new-license-evidence \
  --output /path/to/new-package-output
```

The TDLib builder uses only the pinned, previously cached source; it does not
download anything. Its output is rebuilt with source/debug prefix remapping.
The packager copies it under the fixed loader filename. `--library-dir` can be
repeated for additional explicit local dependency directories. The package
output contains `TeleRush.app`, a ZIP archive, `manifest.json`, and
`SHA256SUMS`. Verify a candidate bundle separately with:

```sh
python3 -B release/package.py qa --app /path/to/new-package-output/TeleRush.app
```

The build uses the SDK path and deployment target defined in `package.py`.
Missing cached inputs or SDK block the workflow; do not work around this by
downloading dependencies without approval. The license collector produces
license-text evidence, not legal clearance.

The API credential file is a private build input containing the owner's
TeleRush application API ID and hash. Supply it only to the build command;
the file is not copied into the app, package, or metadata. The packaged binary
contains the credentials, and the API hash is extractable with application-level
abuse risk. It is not an account secret. Embedded credentials take precedence
without API Keychain reads or writes. Source/direct Cargo builds without a
valid embedded pair may use existing stored API credentials; without them,
connection reports that the build is not configured. The login UI has no
developer-credential form. Existing API items are not deleted. Account
passwords, two-step verification credentials, and TDLib sessions are per-user
and are not compiled into the app.

## Gates and known limitations

- No release has been published. Do not describe this candidate as notarized,
  Developer ID signed, production-ready, or officially affiliated with
  Telegram.
- Runtime minimum-OS compatibility is explicitly untested despite the
  macOS 27.2 Mach-O/bundle declaration.
- Review bundled license evidence for completeness and legal suitability;
  packaging's checks do not establish legal clearance.
- Decide whether and how to distribute only after owner review, OS runtime
  testing, and signing/notarization/distribution decisions.
- The packaged candidate embeds the owner's TeleRush application credentials;
  the build input file itself is not bundled. The API hash is extractable and
  creates application-level abuse risk. Connecting sends/receives data through
  Telegram. No telemetry implementation is present in this candidate.
- TDLib session/database data and files persist under Application Support;
  the database key is in Keychain. Successful local logout cleanup removes
  database/files and that key but preserves API credentials. Exported
  Downloads survive logout. Cleanup failure must not be treated as deletion.
- Notifications are generic and opt-in, but can reveal that a message arrived.
- Telegram terms/privacy review is the user's responsibility; calling the
  app unofficial is not a claim of terms or legal compliance.

See [privacy details](../PRIVACY.md), [security guidance](../SECURITY.md),
and the [project overview](../README.md).
