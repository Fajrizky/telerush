# Account safety

Only launch Rune from a source tree and native library you trust. When
launched without `--demo` (or with `--login`), Rune auto-connects to Telegram.
Embedded builds do not touch macOS Keychain for API credentials or the local
database key; unconfigured source builds may still read an existing API pair
from Keychain. Keep the build cache private. Verify unexpected Keychain
prompts before granting access.

Treat a QR code as a temporary login credential. Never scan one from a
report or another person's screen. Do not record or share the login window.
Use Telegram on a trusted device to review active sessions. Terminate any
unexpected session there, even if you have already removed the local app.
TDLib can acknowledge local logout even if the server request fails.
After signing out or cancelling a scan, check **Settings > Devices** on
your phone and end any remaining TeleRush session. Deleting local data
does not revoke a session on Telegram's servers.

## Application credentials

The packaged candidate is built with the owner's TeleRush application API ID
and hash embedded in its binary. The private credential input file is used
only by the build and is not copied into the app, package, or metadata. Source
and direct Cargo builds without a valid embedded pair can connect using an
existing stored pair. If neither is available, the build reports that it is
not configured; the login UI does not accept developer credentials. Embedded
credentials take precedence and do not trigger API-credential Keychain reads.

An API hash is extractable from a distributed binary. It is not an account
secret, but misuse can create application-level abuse risk; do not describe it
as safe or secret. Account passwords, two-step verification credentials, and
TDLib sessions are per-user and are never compiled into the app.

Existing `api-credentials`, `api-id`, and `api-hash` items are retained but
ignored when a valid pair is embedded. Without an embedded pair, existing
stored values may be used. TeleRush does not write or rotate embedded values.
Do not include API values in bug reports, screenshots or terminal commands.

## Local session data

The Rune login worker uses `~/Library/Application Support/TeleRush/` for
the encrypted TDLib database (`db/`, caching chat info, messages, and file
metadata) and local files (`files/`). Treat the entire directory as private,
including downloaded files. The database key encrypts `db/` but does not
protect every file in this directory.

The app stores its generated database key in
`~/Library/Application Support/TeleRush/database.key` with `0o600` permissions
and `O_NOFOLLOW_ANY`. Do not edit that file or replace it with your Telegram
password. Losing the key can prevent the app from reopening the local
database. Cancel stops the login attempt; it does not revoke an existing
session.

After TDLib accepts logout and reports `authorizationStateClosed`, Rune
irreversibly removes the contents of `db/`, `files/`, and `database.key`.
The TeleRush parent folder is retained. If local cleanup fails, the app
reports that logout was confirmed but cleanup was incomplete; do not assume
local session data was removed. `api-credentials` and legacy `api-id` /
`api-hash` Keychain items are deliberately retained.

## Live conversations and files

After you connect, others may see typing and read status. Only select
files you intend to share. Photos and documents may contain identifying
metadata. A filename or extension does not prove that a file is safe.
TeleRush does not scan downloaded files for malware.

Rune sends a read receipt only for incoming message rows in the active
conversation's committed visible viewport, and only when the Rune window
regains foreground focus. It does not mark background or unfocused messages
read. Opening a chat without a window-focus event, and updating the visible
viewport while the window remains focused, do not currently trigger a receipt;
the former manual **Mark read** control was removed. This is a known limitation,
not an indication that messages were read.

Files exported to Downloads live outside the private TDLib directory.
Signing out does not delete exported copies. Check their source before
opening them, and do not include their paths or contents in bug reports.

The in-app **Attachment Viewer** reads exported files safely using
`O_NOFOLLOW_ANY` and regular-file checks, caps UTF-8 text previews at 16 KiB,
and falls back to metadata for binary files. **Reveal in Finder** runs only
on explicit user click and is restricted to files inside `~/Downloads/`
matching `TeleRush-*.download`.

Clicking an `http://` or `https://` link in a message opens an in-app
**Open external link?** confirmation showing the exact URL before launching
macOS's default handler. Nothing opens automatically.

Desktop notifications can reveal that a message arrived even when the
alert hides its content. Keep them off for a shared screen.

## Private reporting

Report suspected security issues or data exposure privately through GitHub
Security Advisories on `Fajrizky/telerush` before sharing anything publicly.
If GitHub Security Advisories are unavailable, keep the finding local until
the project owner confirms a private channel.

Describe the affected component, expected behavior, and minimal reproduction
using synthetic data only. Never send credentials, session files, personal
data, or raw logs. Agree on disclosure with the owner before publication.
