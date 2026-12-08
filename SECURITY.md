# Security.md
 
## Project Overview
 
Grimoire is a handwriting notebook app for jailbroken Kindle Scribe. It is free software (GPL-3.0-or-later) that functions entirely on-device with no cloud, account, or tracking.
 
## Threat Model

- **Device-local only**: All notebooks, notes, and data remain on the Kindle. No data is transmitted to external servers unless the user explicitly initiates Share or Live view.
- **Jailbreak context**: The app runs on a jailbroken Kindle Scribe. Security relies on the Kindle's own passcode and the sandboxed execution model.
- **No accounts**: Grimoire has no user accounts or passwords. The Kindle's device passcode guards the device; Share and Live view pair each browser with a code the Kindle shows (since 2.4).
- **Network exposure**: Share and Live view serve the Kindle's notebooks and screen on the local network via plain HTTP, to paired browsers.
 
## Core Security Properties
 
### Device Passcode
- The Kindle's device passcode is managed entirely by the Kindle system. Grimoire never reads or stores the passcode — the Kindle's keypad handles authentication.
- When Grimoire starts, the passcode stays enabled throughout the session. Leaving Grimoire while the Kindle shows its screensaver or passcode prompt no longer pauses the passcode (since 2.0.0-beta.2).
- KOReader normally turns the passcode off before Grimoire can run; starting Grimoire from the Library re-enables it.
- The passcode reset code `111222777` erases data — never use it to exit Grimoire.
 
### Share (Wi-Fi)
- Share asks for a pairing code the first time a browser connects (since 2.4). The Share screen shows a six-digit code, and its QR code pairs a phone at once. Each code works once and for five minutes.
- A paired browser keeps a cookie that counts only from the network address it paired from. The Kindle keeps a digest of it, never the cookie itself, in `grimoire/share-browsers.ini`. A browser unused for 30 days is forgotten.
- Settings > General > Share over Wi-Fi lists the paired browsers and forgets them all. Its **Trusted network** switch turns pairing off: then anyone on the same network can open Share while the Share screen is open, as before 2.4.
- A wrong code costs time: the next code from the same address waits 2 seconds, then 4, 8 and so on, up to a minute. After five wrong codes the code shown changes and waits 30 seconds; the QR code keeps working.
- Before pairing, a browser gets only the pairing page and what it needs (its fonts and icons).
- Share answers only requests that name the Kindle's own address (or localhost), and refuses requests that another site's page makes. Opening a link to Share from another site opens the page again from Share itself. Pairing never happens through a link: the code is posted from Share's own page.
- Every answer tells the browser to run only Share's own scripts, never to show Share inside another site's page, never to guess a file's type, and to send no referrer.
- Share drops a connection that sends its request too slowly, or reads its answer too slowly. A download is spooled only when the storage has room above Grimoire's floor.
- Share uses plain HTTP, only while the screen is open, and only on your local network. Pairing does not encrypt the connection: what a paired browser downloads crosses the network as plain HTTP. **Do not open Share on a network you do not trust**, and do not turn on Trusted network there.
- Wi-Fi passwords never reach Grimoire — only network names are kept.
 
### Live View
- Live view and Share are plain HTTP, only while their screen is open, and only on your local network.
- Live view pairs each browser with its own code or QR code; a session lasts until Live view stops, and counts only from the address it paired from.
- While a password is typed on the Kindle (the Wi-Fi password keyboard), Live view sends nothing of the screen. The browser shows "Paused" until the keyboard closes.
- Use them on a network you trust.

### Fetching packages and updates
- The Package Store, widget installs, update checks and apps' web requests use the Kindle's own `curl`, started by its absolute path with none of Grimoire's environment, over HTTPS with TLS 1.2 or later (apps' plain `http://` requests stay plain).
- The Kindle's build reads no environment override for the Store's address or the device model.
- The Store's cache of fetched pictures and licenses is held to 1024 files and 64 MB; the oldest go first.
 
### Fonts and External Files
- Your fonts stay on the Kindle. Grimoire never copies a font into a page, PDF, or anywhere else, and never sends them anywhere.
- Files from outside (PDFs, pictures, fonts) are read in a sandbox: a separate, locked-down copy of Grimoire that has no network access, sees no files, runs as its own user, and may make only a short list of system calls. What it reports is checked before anything is written.
- A font is drawn by Grimoire itself only after it passed that check for exactly its bytes.
- The font check limits: glyph processing timed at 160px, free floor at 4MB storage, 512 files floor.
 
### Erased Ink
- Fully erased strokes are removed by background compaction after a notebook closes.
- A partially erased stroke remains whole in the raw page file; old exporters can show its erased parts.
- Deleted pages and notebooks stay in `grimoire/trash` until you remove them.
 
### Logs (`grimoire.log`)
- Holds no serial number, account, Wi-Fi name or network address.
- Share notes downloads contain no notebook or folder names.
- Never holds a pairing code, a QR code's token or a cookie.
- Never names a font by file or family — only sizes, counts and timings.
 
## Security Practices
 
### Dependencies
- Dependencies are audited via `cargo deny` (run in CI). The `deny.toml` bans `glifo` (vello_cpu's optional text renderer) and limits licenses to permissive ones (MIT, Apache-2.0, BSD-3-Clause, Zlib, Unicode-3.0, Unlicense, 0BSD, GPL-3.0-or-later).
- `multiple-versions` and `wildcards` are banned; known duplicates are listed in `skip` with reasons.
- No unknown registries or git sources allowed — all crates must come from crates.io (the committed Cargo.lock index).
 
### Input / File Handling
- Font files have a maximum size limit (`FONT_FILE_MAX`) before they are refused.
- Font path names are scanned: names starting with `.` are rejected as fonts.
- The font copy job writes only into Grimoire's own folders (`import`, `templates`, `photos`, `fonts`), never at the storage root.
- Write zones are allow-listed: only folders below Grimoire's own folder are writable.
- A font file must pass the check (including size limits) before any bytes are copied or it becomes usable.
 
### Sandboxing
- The sandbox runs on the Kindle with restricted system calls (`sandbox.rs`). The exact system-call rules differ between the host build and the Kindle build (`s1` rules).
- Sandboxed steps are hardened round 2026-11 and documented in `docs/TESTING.md` under "Hardening round (2026-11), sandbox".
 
### Error Handling
- Panic mode is `abort` (never unwind), set in `Cargo.toml` for release builds.
- Debug overflow checks are on (`overflow-checks = true` in dev profile).
- Release builds strip symbols (`strip = true`), use LTO (`lto = true`), and optimize at level 2.
 
## Reporting Security Issues
 
Report security vulnerabilities privately by emailing the project maintainers. Do not publicly disclose issues until they have been addressed.
 
## Compliance
 
- **GPL-3.0-or-later**: All modifications must be released under the same license.
- **On-device only**: No user data leaves the Kindle unless the user explicitly chooses Share or Live view.
- **No tracking**: Grimoire contains no analytics, telemetry, or remote identifier.
 
Last updated: November 2026
