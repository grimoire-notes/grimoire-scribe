**English** | [日本語](Privacy-ja) | [Polski](Privacy-pl)

# Privacy

- **The Device Passcode stays on for a Library start.** Grimoire never reads or stores your
  passcode: the Kindle's own keypad takes it, and Grimoire logs no input while the keypad has the
  screen. This hand-over still needs confirmation on each firmware, and KOReader's own session can
  have turned the passcode off; see [Using Grimoire](Using-Grimoire#passcode).
- **Erased ink.** Fully erased strokes are removed by background compaction after a notebook
  closes. A partially erased stroke remains whole in the raw page file; old exporters can show its
  erased parts. Deleted pages and notebooks stay in `grimoire/trash` until you remove them.
- **Share asks each browser for a code.** The first time a browser connects, it must type the
  code the Kindle shows (or scan its QR code). The Kindle remembers paired browsers by a digest,
  never the cookie itself, and forgets one unused for 30 days; **Settings > General > Share over
  Wi-Fi** forgets them all. **Trusted network** there turns the code off: then anyone on the same
  network can open Share while the Share screen is open. Nobody can once you leave it.
- **`grimoire.log`**, which a bug report asks for, holds no serial number, account, Wi-Fi name or
  network address, and Share notes downloads without notebook or folder names. It never names a
  font of yours either, by file or by family: only sizes, counts and timings.
- **Files from outside are read in a sandbox.** A PDF, a picture or a font you copy onto the
  Kindle is first read by a separate, locked-down copy of Grimoire that has no network, sees no
  files, runs as a user of its own and may make only a short list of system calls; what it
  reports is checked before anything is written. A font is drawn by Grimoire itself only after it
  passed that check for exactly its bytes.
- **Live view and Share are plain HTTP**, only while their screen is open, and only on your local
  network. Pairing decides who is answered, but does not encrypt. Use them on a network you trust.
- **Live view also answers over the USB cable** (since 2.5), with the same pairing code, while the
  USB cable switch on its card is on, as it is at first. The computer on the cable may then reach
  whatever else the Kindle serves too, KOReader's SSH server for one: turn the switch off before
  you plug the Kindle into a computer you do not trust.
- **Link to Napture is off by default.** Turned on (Settings > Link to Napture), it keeps the
  Kindle's share server up so that a computer you paired through Napture can read your notebooks.
  A computer can pair only while Settings > Pair a computer is open on the Kindle, and only once you
  confirm that both show the same number; the Kindle announces itself on the network only while
  that card is open. After pairing, everything they send each other is encrypted. A PDF it sends is
  imported only after you choose Import, and each time it asks to watch the screen the Kindle asks
  you first (it can only watch). Forget a computer in Settings > Paired computers.
- **Live view pauses while you type a password.** While the Wi-Fi password keyboard is on the
  screen, Live view sends nothing and the browser shows "Paused".
- **Wi-Fi passwords are never kept.** A password typed on the Kindle goes straight to Grimoire's
  Wi-Fi helper and is wiped from the keyboard; the helper keeps only the networks' names.
- **Packages and updates are fetched over HTTPS** (TLS 1.2 or later) by the Kindle's own `curl`,
  which starts with none of Grimoire's settings or environment. The Package Store's catalog and
  Grimoire's own updates are signed by Grimoire's maintainers and used only when the signature is
  valid.
- **Your fonts stay on the Kindle.** Grimoire never copies a font of yours into a page, a PDF or
  anywhere else, and never sends it anywhere.
