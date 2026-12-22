# Security.md
 
## Project Overview
 
Grimoire is a handwriting notebook app for jailbroken Kindle Scribe. It is free software (GPL-3.0-or-later) that functions entirely on-device with no cloud, account, or tracking.
 
## Threat Model

- **Device-local only**: All notebooks, notes, and data remain on the Kindle. No data is transmitted to external servers unless the user explicitly initiates Share or Live view, or turns on Link to Napture and pairs a computer.
- **Jailbreak context**: The app runs on a jailbroken Kindle Scribe. Security relies on the Kindle's own passcode and the sandboxed execution model.
- **No accounts**: Grimoire has no user accounts or passwords. The Kindle's device passcode guards the device; Share and Live view pair each browser with a code the Kindle shows (since 2.4).
- **Network exposure**: Share and Live view serve the Kindle's notebooks and screen on the local network via plain HTTP, to paired browsers. Link to Napture, while it is on, keeps the share server up for paired computers, and encrypts everything after pairing. Since 2.5 a computer on the Kindle's USB cable reaches the same server while Live view is on, unless the USB cable switch is off.
 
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
- Live view and Share are plain HTTP, only while their screen is open, and only on your local network and, while Live view is on, on the Kindle's USB cable.
- Over the USB cable (since 2.5): while Live view and the USB cable switch on its card are on (the switch is on at first), a computer on the cable gets an address and can open the same pages, with the same pairing code. Grimoire opens only its own port and the request for an address there, but closes nothing: the Kindle's own firewall may let that computer reach other services too, such as KOReader's SSH server. Turn the switch off before plugging the Kindle into a computer you do not trust.
- Live view pairs each browser with its own code or QR code; a session lasts until Live view stops, and counts only from the address it paired from.
- While a password is typed on the Kindle (the Wi-Fi password keyboard), Live view sends nothing of the screen. The browser shows "Paused" until the keyboard closes.
- Use them on a network you trust.

### Fetching packages and updates
- The Package Store, widget installs, update checks and apps' web requests use the Kindle's own `curl`, started by its absolute path with none of Grimoire's environment, over HTTPS with TLS 1.2 or later (apps' plain `http://` requests stay plain).
- The Kindle's build reads no environment override for the Store's address or the device model.
- The Store's cache of fetched pictures and licenses is held to 1024 files and 64 MB; the oldest go first.

### Signed catalog, signed updates (since 2.4, issue #426)
- Grimoire's maintainers sign the Package Store's catalog and every Grimoire release with Ed25519 keys kept offline on their own computers. The public keys are built into Grimoire (`rust/src/maintainer_keys.txt`); a signature by any listed key is accepted. CI builds and checks a release but never holds a private key.
- A catalog whose signature is missing or does not match is not used. The catalog pins each package to the SHA-256 of its code and to the permissions it declares: a package whose files or permissions differ from those pins is not installed. An update of a package installed from the Store is installed only when it is the build the signed catalog lists.
- The signed catalog can withdraw a package or one build of it. A withdrawn package stops running at once; its saved data is kept until you remove it, and a withdrawn build cannot be installed again.
- Settings > Updates offers a Grimoire release only when its signature is valid, and installs only a package whose SHA-256 is the one the signed release gives. KPM installs Grimoire from that verified copy alone: Grimoire takes its own remote feeds out of KPM.
- The owner's release key has the fingerprint (SHA-256 of the raw 32-byte public key) `be4f72a5db42fc298da5cb16bf9566ee66fb5a969b89c9f1678e21468282fb75`. docs/RELEASING.md, Signing, has how releases are signed and how a key is added.

### Package consent (since 2.4, issue #426)
- Before a package is installed, its trust page shows where it comes from and what it may do. An update or a package of the same id that changes its permissions, its source or its author asks again and shows what changed; an older version is called out. Updates that change none of those install without asking.
- Saved data stays with the source it came from: a package of the same id from another source never receives it. Uninstall asks whether to delete the saved data (the default) or keep it; kept data returns only to a later install from the same source.
- Installing from a repository address and from the `packages/import` folder needs **Developer mode** (Settings > System), off by default. A package found in `packages/import` is shown on its trust page and installed only when you tap Install.
 
### Link to Napture (beta)
- **Off by default.** Settings > Link to Napture turns it on: while it is on and the Kindle is awake, the share server stays up so that a computer paired through Napture can read your notebooks.
- **Pairing starts on the Kindle.** A computer can pair only while Settings > Pair a computer is open on the Kindle. The Kindle and the computer each show a six-digit number: confirm on the Kindle only if the computer shows the same number. The number shows on that card only, never in a toast, the log or Live view.
- **An encrypted link.** After pairing, the computer's requests and the Kindle's answers are encrypted and checked, in sessions that end after 10 minutes unused, when the link is turned off, when the Kindle sleeps, and when the computer is forgotten. Live view's frames travel as they do for a phone watching through Share: unencrypted, on your local network.
- **You decide on the Kindle.** A paired computer's PDF is sent only after you choose Import. Each time a paired computer asks to watch the screen, the Kindle asks first. It can only watch; Live view's icon shows it as for a browser (beside a notebook's panel or in the top right corner, not while a menu or the Pages view covers it), and Stop on Live view's card (Library > Share) ends it at once.
- **Forget a computer** in Settings > Paired computers (with the link on or off). Forgetting ends everything that computer had under way.
- **After updating from 2.4**, computers pair again: the old pairings are removed at the first start.

### Fonts and External Files
- Your fonts stay on the Kindle. Grimoire never copies a font into a page, PDF, or anywhere else, and never sends them anywhere.
- Files from outside (PDFs, pictures, fonts) are read in a sandbox: a separate, locked-down copy of Grimoire that has no network access, sees no files, runs as its own user, and may make only a short list of system calls. What it reports is checked before anything is written.
- The pictures Grimoire draws itself are PNGs it made or KOReader sent: a notebook's paper pictures, the page pictures KOReader sends to annotate, and KOReader's sleep picture. Since 2.4 they are read by a PNG reader written in Rust, with no C code, within limits checked from the file's header before anything is decoded (at most 8192 pixels a side, 40 megapixels, and a memory budget). Every other picture format is read only in the sandbox.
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
 
### Input limits (2.4)
- A page's drawing cost is bounded before it is drawn. A page file over 16 MB, or with more than 20,000 strokes, more than 1,048,576 points or more than 262,144 in one stroke, or whose drawing would cost more than Grimoire's budget, opens as its paper alone with "Too heavy to show": read-only, nothing of its strokes held, its file left as it is. The limits are several times the heaviest real pages, so every page drawn by hand opens as before.
- Memory for a page is taken only for what its file holds, and only within those limits; when that memory is not there, the page opens the same way, as its paper, and its file is left as it is.
- A paste or a sticker that would take a page past those limits is refused before anything is drawn. A clipboard or sticker file is read within the same limits, and its links within 1 MB.
- If Grimoire stops while opening a page or a Library card, the next start holds that item back: the page opens with "Open anyway" instead of opening by itself, so a notebook cannot keep Grimoire from starting.
- Library cards are read within 2 megapixels each, and at most 32 MB of them are kept in memory.
- Package manifests are read within limits on line length (4 KB), nesting (16 levels of blocks, 8 of lists) and size (16,384 keys and items). A manifest, a package list, a package's settings or the Package Store's catalog that gives the same key twice is refused whole. A package's name and author may not hold control characters or characters that draw nothing or turn the text's direction.
- Background work and the Share page's rendering run with a processor-time limit, far above what their work takes.

### Sandboxing
- The sandbox runs on the Kindle with restricted system calls (`sandbox.rs`). The exact system-call rules differ between the host build and the Kindle build (`s1` rules).
- Sandboxed steps are hardened round 2026-11 and documented in `docs/TESTING.md` under "Hardening round (2026-11), sandbox".
 
### Error Handling
- Panic mode is `abort` (never unwind), set in `Cargo.toml` for release builds.
- Debug overflow checks are on (`overflow-checks = true` in dev profile).
- Release builds strip symbols (`strip = true`), use LTO (`lto = true`), and optimize at level 2.
 
## Reporting Security Issues
 
Report a vulnerability privately through GitHub's private vulnerability reporting: the repository's **Security** tab, then **Report a vulnerability** (https://github.com/grimoire-notes/grimoire-scribe/security/advisories/new). Please do not open a public issue or pull request for it. The maintainers answer there and work on the fix in private. Specifics of a vulnerability (how it is reached, what it affects) are published after a release with the fix ships; until then public issues, pull requests and release notes describe a fix only by the guarantee it adds.
 
## Compliance
 
- **GPL-3.0-or-later**: All modifications must be released under the same license.
- **On-device only**: No user data leaves the Kindle unless the user explicitly chooses Share or Live view.
- **No tracking**: Grimoire contains no analytics, telemetry, or remote identifier.
 
Last updated: December 2026
