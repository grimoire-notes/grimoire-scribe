# Releasing Grimoire

How a release is cut: the version bump, the gate, the dry run in CI, the signature, the tag, the
GitHub release, the KPM feed that Settings > Updates reads, and Codeberg; and how the Package
Store's catalog is signed. The KPM side (package, feeds, hotfixes) is
in [KPM.md](KPM.md); what was tried on a Kindle is in [TESTING.md](TESTING.md).

Nothing here happens by itself. The workflow (`.github/workflows/release.yml`) checks and builds on
every pull request and manual run, and **publishes only when a GitHub release is published**: it
then uploads the release's files and writes the KPM feed. Everything before that is done by hand,
on the Mac, after the owner has tried the build on a Kindle. Never bump the version, tag, push a
tag or publish from a work-in-progress branch.

## What a release is

| | |
|---|---|
| Version | `VERSION`: `MAJOR.MINOR.PATCH`, with `-beta.N` or `-rc.N` (N from 1 to 999) for a pre-release |
| Tag | `vVERSION`, annotated, on the commit the last gate passed on, whose binary the owner tested |
| GitHub release | title `Grimoire 2.0 beta 5` (a stable one: `Grimoire 1.2.0`); a beta or RC is a **pre-release** and not Latest; only a stable release is Latest |
| Assets | `Grimoire-VERSION.zip`, `grimoire_KPM_kindlehf.kpkg`, `KOReader-patches.zip`, `SHA256SUMS.txt`, and `manifest.json.sig`, the maintainer's signature (Signing, below) |
| KPM number | `[major, minor, patch*10000+stage]`: beta.N = 1000+N, rc.N = 5000+N, final = 9999. 2.0.0-beta.5 is 2.0.1005, 2.0.0 is 2.0.9999 |
| Feed | the `kpm` branch: `preview/` for any release (a stable one too), `stable/` for a stable one, each with `manifest.json` (for KPM and the builds before 2.4.0) and the signed release Grimoire reads, `release.json` and `release.json.sig`. A feed never moves to an older version |
| Codeberg | the branch and the tag are pushed; no release page or assets so far (there is no API token on the Mac) |

The bytes are reproducible: the same commit, with the same rustc, zig and cargo-zigbuild, makes the
same zip, patches zip and package on any Mac and in the workflow, and `tests/repro_check.sh` (part
of `make check`) builds twice from clean to hold it to that. So the binary the owner tested is the
binary that ships, and the files CI builds are the files the Mac builds: the dry run below compares
them.

## Before the tag

1. **One branch, one commit.** Merge everything the release holds. Since 2026-11-12 (#57) `main` is
   the one line: finished work lands there through pull requests, and a release branch is cut from
   `main` (`release/VERSION`), so the bump, What's new and TESTING commits are made there and merged
   back into `main` once the release is out. (Before, betas were tagged on the branch that built them
   while `main` stayed on the last stable release, or `main` was moved to the tag.) The workflow checks
   out the tag, so the branch it sits on does not matter to it. A stable release goes to `main` first,
   on both remotes.

2. **The toolchain is the workflow's.** The three versions at the top of the workflow
   (`RUST_VERSION`, `ZIG_VERSION`, `CARGO_ZIGBUILD_VERSION`) must be what the Mac builds with, or
   the zip the owner tested differs from the one CI builds. The Makefile's default `RUST_BIN` is
   rustup's `stable`, which moves: pass the pinned toolchain to every make of the release.

   ```sh
   rustup toolchain install 1.97.1 --profile minimal --target armv7-unknown-linux-musleabihf
   export RUST_BIN=$HOME/.rustup/toolchains/1.97.1-aarch64-apple-darwin/bin
   $RUST_BIN/rustc --version      # rustc 1.97.1 (...)
   zig version                    # 0.16.0
   cargo-zigbuild --version       # cargo-zigbuild 0.23.0
   ```

3. **Every crate is at least two weeks old.** `rust/Cargo.lock` decides every crate the build
   downloads, and the policy for everything the workflow downloads is a release at least two weeks
   old. Look at the dates before the tag:

   ```sh
   (cd rust && for c in $(awk '/^name = / { gsub(/"/, "", $3); n = $3 } /^version = / { gsub(/"/, "", $3); if (n != "" && n != "grimoire") print n "/" $3 }' Cargo.lock); do
     curl -s -A 'grimoire-release' "https://crates.io/api/v1/crates/$c" | python3 -I -c 'import json, sys; v = json.load(sys.stdin)["version"]; print(v["crate"], v["num"], v["created_at"][:10])'
   done)
   ```

   `tools/check-crate-dates.py --tag-date YYYY-MM-DD` (the day the tag will be made) does the same for every
   crate in the lock, lists those younger than two weeks at that date with the newest version old enough
   and the `cargo update` line for each, and exits 1 if there are any. `cargo deny check` (the deny job and
   `rust/deny.toml`) holds the licenses, the versions that appear twice and the sources.

   A crate that is younger goes back to its newest version older than that:
   `(cd rust && cargo update -p CRATE --precise VERSION)`, then the gate again. A crate is only ever
   moved to a version that is old enough. Both commands are in a subshell on purpose: the next step
   starts at the repository root, where `make check` and `tools/release-preflight.sh` are.

4. **The bump commit.** One commit, `release: prepare VERSION`, with:
   - `VERSION`. Everything else reads it: the binary (build.rs), the zip's name and README.txt, the
     KPM package, manifest and feed, `dist/`. No code holds a copy of it.
   - `CHANGELOG.md`: the section's `(unreleased)` becomes the date, `(2026-10-30)`; every
     `RELEASE-PLACEHOLDER` line is replaced by its entry in plain words, or deleted. A section of an
     earlier candidate that was never published is marked `(candidate, folded into VERSION)`.
   - `README.md`: the banner, `Pre-release VERSION.` (a stable release has no banner).
   - `docs/TESTING.md`: a `## VERSION` section, with what the owner checked on a Kindle and what
     still needs a device. Claim only what the owner reported.
   - `docs/whatsnew/VERSION.md`, this version's What's new (`docs/whatsnew/2.2.0.md`): every release
     has one, at least a basic one (the owner's rule of 2026-11-05: "every update with changes by
     default has at least a basic what's new"), since the first start after an update opens it by
     itself. Each version's notes are a file of their own in `docs/whatsnew/` (since 2.1.0), and the
     earlier ones stay as they were (the owner, 2026-11-06: "some of them are important").
     **How What's new shows them** (about.rs, since 2.3.0): What's new is a full screen in the
     Settings frame, its title and X at the top, every version's row down the left, newest first, and
     the notes of the row selected in the reader at the right, under the version and its date. It
     opens by itself once at the first start after an update (store.rs `whatsnew_due`, library.rs),
     and from the Apps page's What's new button (the home's Show All); it opens on this version's
     notes, its row selected, and the X or Esc closes it. The reader sets the notes to fit it whole:
     their leading closer first (1.3 down to 1.15), then their type smaller, in half pixels from 44 px
     down to the floor, 34 px (about.rs `fit_in`); notes that do not fit even there take pages, with
     arrows under them. Write the note while the CHANGELOG section is still `(unreleased)` if you
     like; it is dated by the CHANGELOG, whose heading this commit dates (the reader shows
     `unreleased` until then), so the note itself has no date to write. Its title is
     `# What's new (since PREVIOUS VERSION)` (the release before, as `2.1.0`; the reader shows the
     version and its date in the title's place), then the user-visible changes in short bullets from
     the CHANGELOG, then the owner's closing and the `{signature}` line as the last notes had them
     (about.rs's `blocks_of_the_notes` fails a note that does not end with it). The app compiles the
     folder in (build.rs lists it: a file there not named `VERSION.md` stops the build), so the note
     is part of the build the owner tests. For a release the owner vets the note and makes his
     changes to it: send it to him, and put his changes in, before the gate (step 5) and his test
     (step 6). A change after his test is a new gate and a new test, and the build he tested has
     already recorded the version as seen on his Scribe, so changed notes would not open there by
     themselves. Every version released has a file of its own: the preflight refuses a release
     without one, or with the release before's notes again, and the gate's unit test (about.rs,
     `the_archive_is_newest_first_and_one_entry_a_note`) fails a build whose `VERSION` has none.
     Notes that are word for word an older release's (one that is not the release before) show as
     one row naming each version. What's new opens on the newest notes for a version without a file,
     which only a build made with another `VERSION` by hand can be. about.rs's
     `the_browser_lists_every_version_and_reads_the_selected_one` expects every row on one page of
     the left column, and `every_versions_notes_read_whole_and_signed` the signature on the first
     page of every version's notes, both in Gothic and Classic, upright and sideways: so every
     version's notes fit the reader on one page.
     **The scenarios that state the notes**, each set to the new notes in this commit (each names a
     version or counts the rows, so every release changes them):
     - `tests/scenarios/z_about.qs`: the rows (`library.about.entries` and `rows`, one more for each
       release), this version's notes on opening (`note`, its row `marked` 1) on one page (`pages`) at
       the size and leading that fit them (`body_px`, `lead`), with the signature (`signature`),
       upright and sideways; then the row `about.row.2.0.0`, whose place (`marked`) moves down one
       with each release, and its notes' `body_px` and `lead`.
     - `tests/scenarios/z_about_list.qs`: every row, newest first (`library.about.row.N` and
       `row_date.N`: this version's dated as the CHANGELOG's heading now is), this version's row
       marked, the places (`marked`) of the rows it taps, and its comment's version and date.
     - `tests/scenarios/z_about_1_update.qs` and `tests/scenarios/z_about_3_hidden.qs`: the first
       start after an update opens this version's notes (`note`) among all the rows (`entries`,
       `rows`).
     - `tests/scenarios/z_about_classic.qs` states 2.0.0's notes in Classic, upright and sideways:
       it changes only when the reader's width or the notes' look does, but runs with the others.

     `make scenarios SCENARIOS="tests/scenarios/z_about.qs tests/scenarios/z_about_list.qs
     tests/scenarios/z_about_classic.qs tests/scenarios/z_about_1_update.qs
     tests/scenarios/z_about_3_hidden.qs" SCEN_NO_SELFTEST=1` names each check that differs, with
     the value it found, and `build/shots/z_about/`, `build/shots/z_about_list/` and
     `build/shots/z_about_classic/` show the browser and the notes. Notes that would take pages even
     at the floor (34 px) fail that unit test and z_about.qs's `pages`: shorten them, or that rule is
     the owner's to change.
   - `docs/screens/whatsnew.png`, the README's picture of What's new, when its look or the notes
     changed: `build/shots/z_about/01-browser.png` (this version's notes, upright) from the gate of
     step 5, made 620x827 in grey with no date in the file (`magick 01-browser.png -colorspace Gray
     -filter Lanczos -resize '620x827!' -depth 8 -define png:exclude-chunks=date,time whatsnew.png`).
     z_about.qs holds the status bar's clock still and in UTC, so the shot, and the picture made from
     it, are the same on every run. The picture is not in the build, so it can come in the docs
     commit of step 6.
   - `po/grimoire.pot` carries the version in its header: `make l10n` (needs GNU gettext) rewrites
     it, and the .po and .mo files with it. A stale header does no harm.

   Then `tools/release-preflight.sh` checks the version, the changelog's dated heading, the
   placeholders, the README banner, the TESTING section, that `docs/whatsnew/VERSION.md` is there with
   notes in it (a line besides its title and `{signature}`) and that they are not the release before's
   again, spaces and line breaks aside (the newest `vVERSION` tag among the commit's ancestors, other
   than its own tag; its notes are its own `docs/whatsnew/` file, or `docs/WHATSNEW.md` for a release
   before 2.1.0), and a clean tree. The workflow runs it again on the release's tag, first thing; its
   checkout holds the tag's commit alone, so the step fetches the history and the `v*` tags first (a
   failed fetch fails the step). Where neither can tell the release before (a shallow clone, a clone
   without tags), the preflight says `docs/whatsnew/VERSION.md not compared: could not tell the
   previous release` with the reason, and does not fail for that (the file and its notes are still
   checked): fetch them as it says (`git fetch --unshallow --tags`, or `git fetch --tags`) and run it
   again.

5. **The gate on the bump commit.** The version is in the binary, so the gate runs after the bump,
   with the pinned toolchain and no skipped part:

   ```sh
   (
     set -eu
     make check DIST="$HOME/Library/Caches/grimoire-dist"
     cp build/kindle/grimoire "$HOME/Library/Caches/grimoire-dist/tested-grimoire"
   )
   ```

   (The subshell with `set -eu` is what makes a failed gate stop the copy: without it the `cp` can
   take a binary an earlier build left, and the block still ends well.)

   `make check` is `make rust-check` plus the zip and its launchers, the clean-build comparison, the
   KPM package and the KOReader patches, and ends by collecting `Grimoire-VERSION-COMMIT/` in
   `DIST` (never in Downloads): the zip, the patches zip, the `.kpkg`, the two manifests,
   `SOURCE.json` and a `SHA256SUMS.txt` of all of them.
   Read the log for `skip` lines. Set `GRIMOIRE_TEST_PORT` when another session uses the share
   server's port.

6. **The owner's test.** Install that bundle on the Kindle (README, Install; or KPM, docs/KPM.md).
   The owner's results go into `docs/TESTING.md` as a docs-only commit on top of the bump commit,
   and nothing else may follow the test: a fix is a new commit, a new gate and a new test. A commit
   changes the zip (its files carry the commit's time, and `BUILD_ID` is the checksum of what holds
   them) but not the binary, so after the docs commit run `make check` again on it and compare:

   ```sh
   (
     set -eu
     make check DIST="$HOME/Library/Caches/grimoire-dist"
     cmp build/kindle/grimoire "$HOME/Library/Caches/grimoire-dist/tested-grimoire"
     echo "the tested binary"
     tools/release-preflight.sh v2.0.0-beta.5
   )
   ```

   (For another version, write its tag in place of `v2.0.0-beta.5`.) The `cmp` stands alone, so a
   binary that differs from the tested one ends the block before the preflight can say anything good.

   The commit that is tagged is that docs commit. Its dist bundle, not the tested one, is what the
   dry run below compares with CI.

## The dry run in CI

Push the branch to GitHub and start the workflow on it. It builds, checks and uploads the
`grimoire-release` artifact, and publishes nothing (only a published release does):

```sh
git push github BRANCH
gh workflow run release.yml --ref BRANCH -R grimoire-notes/grimoire-scribe
gh run list -R grimoire-notes/grimoire-scribe --workflow release.yml --limit 3
gh run watch RUN -R grimoire-notes/grimoire-scribe --exit-status
```

(A pull request runs the checks too, split over parallel jobs, but neither the two clean builds nor
the `grimoire-release` artifact: the dry run is this manual run, which does everything a push to
`main` does; docs/TESTING.md, The automated checks, has the jobs. Branch protection on `main` must
require the `gate` job, the one that sums them up, not `package`: docs/TESTING.md, The required check.) Then compare what CI built with
what the owner tested, byte for byte:

```sh
(
  set -eu
  rm -rf /tmp/grimoire-ci
  gh run download RUN -R grimoire-notes/grimoire-scribe -n grimoire-release -D /tmp/grimoire-ci
  D="$HOME/Library/Caches/grimoire-dist/Grimoire-VERSION-COMMIT"   # the bundle's real directory
  for f in Grimoire-VERSION.zip KOReader-patches.zip grimoire_KPM_kindlehf.kpkg manifest.json manifest.v2.json; do
    cmp "/tmp/grimoire-ci/$f" "$D/$f"
    echo "same  $f"
  done
)
```

(Write the version in `Grimoire-VERSION.zip` and the KPM number in `grimoire_KPM_kindlehf.kpkg`:
`Grimoire-2.0.0-beta.5.zip` and `grimoire_2.0.1005_kindlehf.kpkg`. Compare only these five files:
the two `SHA256SUMS.txt` and the two directories differ on purpose, since the bundle also holds
`SOURCE.json` and the manifests.) The block stops at the first file that differs, and its status is
then not 0. All five must be the same. If one is not, **do not release**: the owner tested other bytes than CI
would publish. The usual causes are a different rustc, zig or cargo-zigbuild version, a different
crate in `Cargo.lock`, or a path or environment that reached the binary (tests/repro_check.sh
looks for the last kind). Fix the cause, gate, test again.

A job that fails on the runner rather than on the code (a timing check on a busy runner, or "The job was not
acquired by Runner" when GitHub has no macOS runner free) is run again alone, with the files of the first attempt
kept: `gh run rerun RUN --failed -R grimoire-notes/grimoire-scribe`. A check that fails a second time is a failure.
The publish job's first real run was 2.1.0-beta.2's (2026-11-12): it uploaded the files and wrote the preview feed.

## Signing

From 2.4.0 on, Grimoire installs an update only when one of its maintainers signed it, and uses the
Package Store's catalog only when it is signed (issue #426). The signatures are made on the
maintainer's Mac, offline from CI: **CI never holds a private key.** It builds and checks the
release, and the publish job verifies the maintainer's signature and refuses to publish without it.

**Keys.** Each maintainer has one Ed25519 key. The private half stays on their own computer; only the
public half enters the repository, as one line of `rust/src/maintainer_keys.txt`, which Grimoire
builds in (`rust/src/sigs.rs`) and the release tools read (`tools/release_sig.py`). A signature by
**any** listed key is accepted. Today the list is:

| Maintainer | Fingerprint (SHA-256 of the raw 32-byte public key) |
|---|---|
| ganten1998 (owner) | `be4f72a5db42fc298da5cb16bf9566ee66fb5a969b89c9f1678e21468282fb75` |

`python3 -I tools/release_sig.py keys` prints the list's fingerprints. The owner's key is in
`~/.config/grimoire-release-signing/` on the Mac (`release.key`, mode 600, in a folder of mode 700;
`release.pub` beside it); keep a backup of that folder off the Mac. A lost key cannot be recovered: a build signed
by no listed key reaches nobody, so a new key must be listed in a release that is still signed by a
listed one.

**Adding a maintainer** is one line. The new maintainer makes a key on their own computer and shares
only the public half:

```sh
openssl genpkey -algorithm ed25519 -out release.key && chmod 600 release.key
openssl pkey -in release.key -pubout -out release.pub
python3 -I tools/release_sig.py line release.pub NAME   # the line for rust/src/maintainer_keys.txt
```

(OpenSSL 3 or newer: `brew install openssl@3` on a Mac.) The line goes into `rust/src/maintainer_keys.txt`
in a pull request; from the release that carries it, that key's signatures are accepted. Taking a key
away is deleting its line; the builds already shipped keep accepting it until they are updated.

**Signing a release.** After the dry run's five files compared the same, sign the manifest of the
bundle (the same bytes as CI's):

```sh
tools/sign-release.sh ~/.config/grimoire-release-signing/release.key "$D/manifest.json"
```

It writes `$D/manifest.json.sig`, the detached signature (64 raw bytes), checks it against the listed
keys, and prints whose key signed it (`signed by ganten1998 (owner), made 2026-12-07`). It reads the
key from the path given and never copies or prints it. The signature is attached to the GitHub release as it is created (Tag and publish,
below). The publish job downloads it, verifies it against the manifest it built
(`tools/release_sig.py verify`), and stops before uploading anything when it is missing or is not a
listed key's; then `tools/kpm-feed.py --signature` writes each channel's `release.json` (the signed
bytes) and `release.json.sig`. Settings > Updates fetches those two, checks the signature, and checks
the package's SHA-256 against the signed manifest before KPM installs it.

**Rollout.** The builds before 2.4.0 update through KPM's feed (`manifest.json`) without a signature, and
so install the first signing release (the first 2.4.0 build published) as they always did. From that release on,
a Kindle refuses an unsigned or wrongly signed update, and a Store catalog without a valid signature.
So before the first signing release is published: the owner's key is listed (done), the Package
Store's catalog is pinned and signed (below), and the signed update path has been tried on a Kindle
with a test feed. The feeds move to the grimoire-notes organization with it; the old addresses redirect.

**The Package Store's catalog.** The catalog (`index.json` of grimoire-notes/package-store-contents)
pins each package: `sha256`, the SHA-256 of the artifact its manifest names, and `capabilities`, the
permissions its manifest declares. Grimoire refuses a package whose manifest differs from those pins,
and passes over an entry without them. A top-level `revoked` list (`[{"id": ..., "sha256": ...}]`, no
`sha256` for every build of the id) withdraws a package: a Kindle that reads the signed catalog stops
running it and keeps its saved data. After any change to the catalog, in the catalog's repository:

```sh
python3 -I PATH/TO/grimoire-scribe/tools/store-pins.py index.json    # fills and checks the pins
PATH/TO/grimoire-scribe/tools/sign-release.sh ~/.config/grimoire-release-signing/release.key index.json
git add index.json index.json.sig && git commit -m "Pin and sign the catalog" && git push
```

`index.json.sig` must be committed with every change to `index.json`: a Kindle fetches both, and a
catalog that does not match its signature is not used (the Store says so).

## Tag and publish

Only now, and only when the owner says so. Both remotes get the branch and the tag; GitHub's
release is what publishes.

```sh
git tag -a vVERSION -m "Grimoire VERSION" COMMIT
git push github BRANCH vVERSION
GIT_SSH_COMMAND='ssh -o IdentityAgent=none -o BatchMode=yes' git push codeberg BRANCH vVERSION
```

(`IdentityAgent=none` is for a shell without the login agent, as Claude Code's; in the owner's own
terminal plain `git push codeberg ...` works.) Write the release notes as `notes.md` in the style of
the earlier releases (`gh release view v2.0.0-beta.3`): one sentence on what the release is, the
user-visible changes in short bullets from the CHANGELOG, how to install it, which feed and which
Latest it does or does not move, and one line of what the owner checked on a Kindle, with its
firmware. Then:

```sh
gh release create vVERSION -R grimoire-notes/grimoire-scribe --verify-tag --title "Grimoire 2.0 beta 5" \
  --notes-file notes.md --prerelease --latest=false "$D/manifest.json.sig"
```

(The signature is the one asset given by hand; the publish job uploads the rest after it checked it.)

A stable release drops `--prerelease --latest=false`. The workflow's `release: published` run
starts at once: it checks the tag against `VERSION` and the pre-release flag against the version's
suffix, runs the preflight and the whole gate, builds the files, uploads them to the release,
and, once they are there, writes the feed. It never replaces an existing asset: a file already
on the release (uploaded earlier from verified bytes) must be byte-identical or the job fails.

```sh
gh run watch $(gh run list -R grimoire-notes/grimoire-scribe --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId') \
  -R grimoire-notes/grimoire-scribe --exit-status
```

### Codeberg

The push to Codeberg above is all it gets by default. A release page there is optional
and is made in the web UI (Releases > New release, choose the tag, paste the same notes, attach
the four files from the GitHub release), because no API token is stored on the Mac.

## The feed, and the updater

The workflow's publish job writes the feed: it checks out the `kpm` branch, runs
`tools/kpm-feed.py build/kpm/manifest.json FEED`, and pushes the commit
`Publish Grimoire vVERSION to KPM`. A beta or RC changes `preview/` only; a stable release changes
`stable/` and also `preview/`. Settings > Updates on a Kindle then offers it: Grimoire fetches its
channel's `release.json` and `release.json.sig`, checks the signature with the keys built in, and
offers the version the signed manifest gives (docs/KPM.md, Updating). That needs what the publish job
guarantees: the release's `.kpkg` is downloadable at the URL in the manifest, its sha256 is the
manifest's, its KPM number is higher than the installed one, and the signature is a listed key's.

The updater first exists in 2.0.0-beta.5. A Kindle on an older version has no Updates sheet: it
gets beta.5 from the zip, or from KPM after the preview feed is added by hand (docs/KPM.md,
Updating); from beta.5 on, the sheet offers each later release.

Check the result a few minutes after the run (raw.githubusercontent.com caches briefly):

```sh
curl -s https://raw.githubusercontent.com/grimoire-notes/grimoire-scribe/kpm/preview/manifest.json | python3 -I -c \
  'import json, sys; a = json.load(sys.stdin)["packages"]["grimoire"]["artifacts"][0]; print(a["grimoire_version"], a["version"], a["url"], a["sha256"])'
gh release download vVERSION -R grimoire-notes/grimoire-scribe -D /tmp/grimoire-rel --clobber
(cd /tmp/grimoire-rel && shasum -a 256 -c SHA256SUMS.txt)
```

The printed version, KPM number and URL are the release's, and its `.kpkg`'s sha256 is the
manifest's. If the publish job could not write the feed (the assets are uploaded, the push
failed), do what it does by hand. The manifest is the one of the gate's bundle (`$D` above), the
same bytes as the workflow's:

```sh
git fetch github kpm && git worktree add /tmp/grimoire-feed FETCH_HEAD
python3 tools/kpm-feed.py $D/manifest.json /tmp/grimoire-feed --signature $D/manifest.json.sig
cd /tmp/grimoire-feed && git add -A && git commit -m "Publish Grimoire vVERSION to KPM preview" && git push github HEAD:refs/heads/kpm
cd - && git worktree remove --force /tmp/grimoire-feed
```

## When something fails

- **The run failed on the runner (network, a download, time).** Re-run the failed jobs
  (`gh run rerun RUN --failed`): the commit is the same, so the bytes are. The publish job can be
  re-run on its own and is safe to: it uploads only what is missing and checks the rest.
- **The run failed because of the tree** (a check, the preflight, a pin). The release was cut too
  early. If the feed was not written (check the `kpm` branch), delete the release and the tag
  (`gh release delete vVERSION --cleanup-tag -y`, then `git push codeberg :refs/tags/vVERSION`), fix
  the tree, gate, test, and tag again. If the feed was written, the version is spent: cut the next.
- **The publish job stopped at the signature.** The release has no `manifest.json.sig`, or one no listed
  key made over this manifest. Nothing was uploaded and no feed was written. Sign the bundle's manifest
  (Signing, above), attach it (`gh release upload vVERSION "$D/manifest.json.sig" --clobber -R
  grimoire-notes/grimoire-scribe`) and re-run the publish job.
- **An existing asset differs from the new bytes.** The job fails on purpose. A published version is
  never reused: KPM compares only the numbers, so a rebuilt package under the same version is never
  offered as an update. Cut the next version.
- **A bad release is in the feed.** The next version replaces it for everyone at their next Check for
  updates. To take it out sooner, revert the feed's commit on the `kpm` branch (plain git; the
  channel then offers the version before it). Notebooks are never touched by an install either way.
- **A tag was pushed too early.** Before the release is published, a tag can be moved or deleted;
  the workflow only runs on a published release.

## What the workflow pins, and how to move a pin

Every download is a pinned version at least two weeks old when it is first used. To move one, look
up its date first and write the new version only if it is old enough; the Mac and the workflow
change together, and the dry run above compares them.

| What | Where it is pinned | Checked by |
|---|---|---|
| rustc, cargo, the Kindle's standard library | `RUST_VERSION` (rustup; 1.97.1 was built 2026-07-14) | rustup's own signed manifest; the job fails if `rustc --version` differs |
| zig | `ZIG_VERSION` (0.16.0, 2026-04-13) and its sha256 in the "Install zig" step | `shasum -c` against the hash written in the workflow, not one that came with the download |
| cargo-zigbuild | `CARGO_ZIGBUILD_VERSION` (0.23.0, 2026-06-16), `cargo install --locked` | crates.io's checksums and the crate's own lockfile; the job fails if `--version` differs |
| the app's crates | `rust/Cargo.lock` (`cargo fetch --locked` fails on a lockfile that would change) | crates.io's checksums |
| actions | commit SHAs: `actions/checkout` v4.4.0, `setup-python` v5.6.0, `upload-artifact` v4.6.2, `download-artifact` v4.3.0 | the SHA |
| the vendored C | `third_party/`, in the tree | git |

After moving `RUST_VERSION` or `ZIG_VERSION`, run the Scribe check of docs/TESTING.md, "Hardening round
(2026-11), sandbox", again before a tag: the system calls a worker makes come from the standard library
and the C library those two bring.

Not pinned: the Homebrew test tools (gettext, luajit, ImageMagick, ShellCheck, luacheck) and the
runner image's Node and Xcode. They run checks and the host build; none of them makes a byte of a
release file (the Kindle binary is rustc and zig, the zips and the package are Python and the tree).
To pin a zig sha256 for a new version: `curl -s https://ziglang.org/download/index.json`, the
`aarch64-macos` and `x86_64-macos` entries of that version.

## Hotfixes

A hotfix is the next version on its channel through this same process: docs/KPM.md, Hotfixes.
