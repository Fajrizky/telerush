# Privacy

TeleRush is an unofficial, experimental Telegram client. Launching Rune
without `--demo` (or with `--login`) connects automatically to Telegram. Telegram
handles the account, network traffic, and server-side data; TeleRush is not
Telegram and is not endorsed by Telegram. Review Telegram's terms and privacy
information before use. This notice is not a claim of legal or terms
compliance.

## Data and storage

The packaged candidate includes the owner's TeleRush application API ID and
hash in its binary; QR-login users do not provide developer credentials. The
hash is extractable and carries application-level abuse risk; it is not an
account secret. The private build input file is not copied into the app,
package, or metadata. Embedded credentials take precedence without API
Keychain reads or writes. A source/direct build without an embedded pair can
use an existing stored pair; otherwise it reports that the build is not
configured. The login UI does not accept developer credentials. Existing API
credential items are retained and never deleted. Account passwords, two-step
verification credentials, and TDLib sessions remain per-user and are never
compiled into the app.

The Rune login worker stores TDLib database data (chat info, cached messages,
and file metadata) in `~/Library/Application Support/TeleRush/db/` and local
TDLib files in `~/Library/Application Support/TeleRush/files/`. These can
include authentication/session data, cached chat history, and downloaded
content. The database key is stored locally in
`~/Library/Application Support/TeleRush/database.key` with `0o600` permissions
and `O_NOFOLLOW_ANY`; do not assume this protects every file in Application
Support. Treat the directory as private.

The Rune prototype stores UI preferences (appearance, text size, message
density, sidebar width, and send shortcut) in
`~/Library/Application Support/TeleRush/settings.json` using `0o600` file
permissions and `O_NOFOLLOW_ANY`. This file contains UI preferences only,
never messages, chat titles, or credentials, and is retained across logout.
Launching with `--empty` skips loading or writing settings.

The optional in-app **Resources & Diagnostics** panel queries local macOS
process and system metrics (`ps`, `footprint`, `df`, and `sysctl`) only while
the panel is open and not paused. Nothing is transmitted over the network or
logged to disk, and no polling runs while the panel is closed or in `--empty`
mode.

After TDLib accepts logout and reports a closed authorization state, Rune
deletes the contents of `db/`, `files/`, and `database.key`. It
retains the parent TeleRush directory and API credential Keychain items.
Cleanup can fail; the app reports incomplete cleanup, so do not assume data was
removed in that case. Logout is local and does not guarantee that a Telegram
server session was revoked. Verify active sessions in Telegram's
**Settings > Devices**.

Files explicitly exported by the user to `~/Downloads/TeleRush-*.download`
are outside the TDLib directory and survive logout. Remove them separately if
no longer wanted. Incoming files are not scanned for malware.

Desktop notifications are optional and opt-in. Their alert is generic and
does not include the sender, chat, or message, but can still reveal that a
message arrived. Keep notifications disabled on shared screens.

No telemetry implementation is present in this alpha candidate. This is not a
promise about future versions or third-party services; connecting necessarily
communicates with Telegram, and the app's dependencies are part of the
software. Do not send credentials, session files, personal data, or raw logs
in reports.

## Release status and limitations

The current alpha candidate is signed ad-hoc, not Developer ID signed and not
notarized. Its Mach-O deployment metadata and bundle declare a minimum of
macOS 15.0, but runtime compatibility across all supported macOS versions has
not been validated. The project is unofficial, and release/license review,
minimum-OS runtime testing, and any distribution/notarization decision remain
gates; do not interpret this notice as a security audit or legal clearance.

See [account safety guidance](SECURITY.md) and the
[release packaging notes](release/README.md).
