# KPM installation and release pipeline

Grimoire packages the tested self-contained ZIP launcher as a KPM v2 `.kpkg`. The initial target
is the **Kindle Scribe on kindlehf**. KPM's platform field cannot restrict the package to Scribe
models; other kindlehf Kindles do not gain pen support by installing it.

Download the `.kpkg` from the release and copy it to the Kindle. From an existing Kindle shell:

```sh
/var/local/kmc/bin/kpm -y install file:///mnt/us/Downloads/grimoire_2.0.1001_kindlehf.kpkg
/var/local/kmc/bin/kpm launch grimoire
```

Replace the filename with the asset actually downloaded. The Library launchers call `kpm launch
grimoire`; the complete app stays in KPM's package directory and unpacks into `grimoire/app` on
first launch. A reset-calibration Library item is included. Close Grimoire before installing,
upgrading or removing it. Quit KOReader before a normal Library launch.

Installation can migrate the two official manual Grimoire launchers. It stages both beside their destinations before
replacing either (the Kindle blocks cross-directory moves into Documents), restores them if a hook fails, and refuses unrelated documents with those
names. An existing running Grimoire blocks the hook. KPM itself controls package extraction and
upgrade rollback; the hook cannot make KPM's own package replacement transactional.
Temporary installer bookkeeping lives in `/tmp`, leaving an older `quire/` data directory
eligible for the payload's normal first-launch migration instead of creating an empty `grimoire/`.

Uninstall with `kpm -y uninstall grimoire`. Only unchanged KPM Library launchers are removed.
**All `grimoire/` data remains**, including notebooks, settings, PDFs, mappings and unpack cache.
That cache may still serve an explicitly installed KOReader plugin or manual installation.
Remove the data folder yourself only when you intend to delete it. KPM installation/removal never
installs or removes KOReader plugins, patches, fonts, PIN flags or root filesystem files.

## Updating

**From Grimoire (2.0.0-beta.5 on): Library > Settings > Updates.** It needs KPM (installed with the
jailbreak) and Wi-Fi, and nothing typed. From 2.4.0 on, Grimoire installs only a release its
maintainers signed (issue #426; docs/RELEASING.md, Signing):

- **Check for updates** checks that KPM is there and takes Grimoire's own remote feeds out of KPM, so
  KPM never installs a Grimoire that Grimoire has not verified. Then it fetches the channel's signed
  release, `release.json` with `release.json.sig` beside it on the `kpm` branch, and checks the
  signature against the maintainers' keys built into it. A release whose signature is missing or
  wrong is not offered ("The update is not signed by Grimoire's maintainers"). The channel is a beta's
  own (betas and releases: preview) or a release's (releases only: stable); a tap changes it.
- **Update to ...** downloads the release's package and checks its SHA-256 against the signed release
  (other bytes are deleted, and nothing is installed). It writes the package to `grimoire/.cache/update/`
  with a one-package KPM feed beside it, writes the request and leaves Grimoire: KPM's hooks refuse to
  replace a running Grimoire. The launcher, as it finishes, starts `update.sh install` from a copy in
  `/tmp`; once the launcher is gone it adds that local feed to KPM, runs `kpm update` and
  `kpm --fbink -y install grimoire` (its progress on the screen), takes the feed and the package away
  and starts Grimoire again. Started from KOReader, KOReader comes back instead, and opens the new
  Grimoire next time. No verified package, or an install KPM refuses, leaves `grimoire/.update-failed`,
  and Grimoire says so at its next start (the details are in `grimoire.log`). Notebooks are never
  touched: the hooks keep `grimoire/` through every install. Closing Settings while it downloads drops
  the download: Grimoire never leaves under a page you went on to.

The builds before 2.4.0 still read the channels' `manifest.json` through KPM as before, and install
the first signing release that way; from it on, every update is verified.

kindle/app/update.sh does the KPM side (`check preview|stable`, `install PID [hosted]`);
tests/test_update_sh.py runs it against a stand-in `kpm`.

**By hand.** Once a release has been published through the workflow (Build and publication, below),
add the feed of the channel you want, then install or update Grimoire by name. On the Kindle, the
search bar did not accept the punctuation of a feed URL, so add the feed from a shell on the Kindle
(over SSH, for example) with the `kpm` command:

```sh
/var/local/kmc/bin/kpm add-repo https://raw.githubusercontent.com/grimoire-notes/grimoire-scribe/kpm/preview/manifest.json
/var/local/kmc/bin/kpm -y install grimoire
```

Updates from a feed run Grimoire's upgrade hooks. They were tested with KPM 0.2.2, from local test
feeds (1.1.0-beta.2 to 1.1.0-rc.1, then 1.1.0-rc.1 to 1.1.0-rc.2), and 1.1.0-rc.3 was installed
with KPM 0.2.4. 2.0.0-beta.1 (KPM 2.0.1001) sorts after those candidates (KPM 1.1.5001 to
1.1.5003).

**KPM 0.2.2 local-file limitation:** installing a second `file://...kpkg` over an already installed
package can fail in KPM's dependency resolver before Grimoire's hooks run. Its `upgrade` command
also skips locally installed packages. This was seen with KPM 0.2.2 and has not been checked again
with 0.2.4. For a manual-file update, download the new package first, close Grimoire, then use:

```sh
/var/local/kmc/bin/kpm -y uninstall grimoire
/var/local/kmc/bin/kpm -y install file:///mnt/us/Downloads/grimoire_2.0.1001_kindlehf.kpkg
```

The hooks retain `grimoire/` through both commands. This uninstall/reinstall fallback was tested
against the same notebook/settings sentinels left by the beta app. A normal repository update
uses KPM's upgrade hooks and does not need that workaround.

## Build and publication

`make kpm-package` builds the ZIP first, then `tools/kpm-package.py` produces the deterministic
package, repository manifests and checksum in `build/kpm`. `make check` includes KPM tests. The steps
of a release, from the version bump to the feed, are in [RELEASING.md](RELEASING.md).

Merge the workflow onto the default branch before publishing the first release through it.
The GitHub release workflow runs the full checks. Only a **published GitHub release** uploads
the ZIP, optional patches, KPM package and checksums, then updates the repository's `kpm` branch.
Pull requests, pushes and manual workflow runs validate/build without publishing. Tag and VERSION
must match, and GitHub prerelease status must match the version suffix.

Both feeds exist. A beta or RC writes only the preview feed, which holds 2.0.0-beta.3 as KPM
2.0.1003 today; publishing 2.0.0-beta.5 advances it to 2.0.1005. The stable feed already holds
Grimoire 1.2.0 as KPM 1.2.9999, and publishing beta.5 leaves it unchanged:

- Preview: `https://raw.githubusercontent.com/grimoire-notes/grimoire-scribe/kpm/preview/manifest.json`
- Stable: `https://raw.githubusercontent.com/grimoire-notes/grimoire-scribe/kpm/stable/manifest.json`

(The project moved to the grimoire-notes organization; the old ganten1998 addresses redirect.) Beside
each channel's `manifest.json`, the publish job writes `release.json` and `release.json.sig`: the
release's manifest exactly as the release built it, and the maintainer's signature of it. Settings >
Updates reads those, not the manifest. A feed added by hand is the unverified path for a first install
by hand; Grimoire's own Check for updates takes it out of KPM again.

**Preview is at 2.0.1003 and beta.5 moves it to 2.0.1005; stable is at 1.2.9999 and a beta does not
touch it.** Add only the channel you want (see Updating for how). A future stable release updates
stable and also goes into preview, unless preview already holds something newer, so preview
subscribers are offered it too. A beta or RC updates preview only. Neither channel ever moves to
an older version: a stable release older than the preview's current beta leaves preview as it is.
Publication refuses to overwrite release assets with different bytes, refuses to replace a version
with different metadata, and ignores older versions. Rerunning only the publish job reuses the
checked artifact; rebuilding the same published version with different bytes requires a new version.
The channel is written only after release assets are uploaded successfully.

KPM v2 only compares three integers. Grimoire encodes `major.minor.patch` as
`[major, minor, patch*10000+stage]`: beta.N=1000+N, rc.N=5000+N, final=9999 (N=1..999).
So 2.0.0-beta.N appears as KPM 2.0.(1000+N), 2.0.0-rc.N as 2.0.(5000+N) and 2.0.0 as 2.0.9999:
2.0.0-beta.1 is KPM 2.0.1001, and Grimoire still displays 2.0.0-beta.1.
This keeps beta < RC < final < next patch without relying on unsupported version suffixes.

## Hotfixes

A hotfix goes out as the next version on its channel, through the same workflow, and reaches every
Kindle at its next **Check for updates**:

1. Branch from the release's tag: `git switch -c hotfix/2.1.1 v2.1.0` (or from the beta's tag for a
   beta: the fix is the next beta).
2. Fix it, with the targeted tests that cover it, and run the full `make check` once.
3. Bump `VERSION`: a release's hotfix is the next patch (2.1.0 to 2.1.1, KPM 2.1.19999); a beta's is
   the next beta (2.0.0-beta.5 to beta.6, KPM 2.0.1006). Add its CHANGELOG entry.
4. Tag, push both remotes, and publish the GitHub release (a beta as a prerelease). The workflow
   checks, uploads, and writes the channel; preview subscribers get a stable hotfix too.
5. Merge the fix back into the branch the next version comes from.

A version is never reused: KPM compares only the numbers, so a rebuilt package with the same version
is never offered as an update.

## The official KMC repository

KPM comes with one feed, the official KMC repository (`https://repo.kindlemodding.org/manifest.v2.json`,
id `kindlemodding`), curated by the KindleModding maintainers through pull requests to
github.com/KindleModding/repo, and holding its packages' files itself. A Grimoire listed there would
install with `;kpm install grimoire` and nothing else on any jailbroken Kindle; each version would
be another pull request to it. That suits stable releases (from 2.0.0), not betas or hotfixes,
which stay on Grimoire's own feeds.

## Contract and validation

The package follows the [official KPM hook contract](https://kindlemodding.org/kindle-dev/kpm/creating-a-package.html)
and [KPM source](https://github.com/KindleModding/KPM): root manifest, POSIX shell hooks, kindlehf
filter, no root filesystem writes. Tests cover deterministic output, platform checks, launcher
ownership, staged failure, install/upgrade/remove, argument forwarding, notebook preservation and
channel ordering. Device evidence is recorded in [TESTING.md](TESTING.md).

Release 1.2.0 is available on the stable feed as package 1.2.9999. The preview feed keeps its
numerically newer 2.0 beta; users switching from that beta should use the stable feed or install
the 1.2.0 package directly. Notebook data is retained.
