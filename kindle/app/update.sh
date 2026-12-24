#!/bin/sh
# update.sh: Grimoire's updates through KPM (Settings > Updates; docs/KPM.md, Updates). KPM installs only
# a package Grimoire has verified: Grimoire fetches the channel's signed release, checks its signature
# with the maintainers' keys built into it, downloads the package, checks its SHA-256, and writes it to
# grimoire/.cache/update/ with a one-package KPM feed beside it (manifest.json). This script never
# fetches anything itself.
#   check preview|stable  says KPM is there, and takes Grimoire's remote feeds (grimoirepreview,
#                         grimoirestable) out of KPM, so KPM never installs a Grimoire Grimoire has not
#                         verified. Exit 3: no KPM; 4: the feeds could not be listed or taken out.
#   install PID [hosted]  run by the launcher as it leaves (from a copy in /tmp, as the update
#                         replaces this file): once the launcher PID is gone (KPM's hooks refuse
#                         while it runs), installs the verified package from the local feed with KPM,
#                         showing its progress on the screen, takes the feed and the package away, and
#                         starts Grimoire again, unless KOReader had started it (KOReader is back by
#                         then). No local feed, or a failed install, writes grimoire/.update-failed,
#                         which Grimoire tells about at its next start.
# GRIMOIRE_KPM (tests only): the kpm to use. GRIMOIRE_ROOT: the data folder (default /mnt/us/grimoire).
set -u
KPM=${GRIMOIRE_KPM:-/var/local/kmc/bin/kpm}
ROOT=${GRIMOIRE_ROOT:-/mnt/us/grimoire}
LOCAL=$ROOT/.cache/update

# Takes Grimoire's feeds out of KPM, whatever address they have. Fails when KPM cannot list or remove them.
upd_feeds_out() {
    repos=$("$KPM" list-repo 2>&1) || {
        printf '%s\n' "$repos" >&2
        return 1
    }
    for id in grimoirepreview grimoirestable; do
        case $repos in *"- $id -"*) "$KPM" remove-repo "$id" >&2 || return 1 ;; esac
    done
    return 0
}

upd_check() {
    case "${1:-}" in
    preview | stable) ;;
    *) echo "usage: update.sh check preview|stable" >&2; exit 2 ;;
    esac
    [ -x "$KPM" ] || { echo "update.sh: no KPM at $KPM" >&2; exit 3; }
    upd_feeds_out || exit 4
    exit 0
}

upd_install() {
    pid=${1:-}
    hosted=${2:-}
    case $pid in '' | *[!0-9]*) echo "usage: update.sh install PID [hosted]" >&2; exit 2 ;; esac
    echo "update.sh: waiting for the launcher to finish"
    i=0
    while kill -0 "$pid" 2>/dev/null && [ $i -lt 300 ]; do
        i=$((i + 1))
        sleep 0.2
    done
    echo "update.sh: installing the verified Grimoire"
    rm -f "$ROOT/.update-failed"
    if [ ! -f "$LOCAL/manifest.json" ]; then
        echo "update.sh: no verified update was found in $LOCAL" | tee /tmp/grimoire-update.log > "$ROOT/.update-failed"
    elif ! { upd_feeds_out && "$KPM" add-repo "file://$LOCAL/manifest.json" && "$KPM" update &&
        "$KPM" --fbink -y install grimoire; } > /tmp/grimoire-update.log 2>&1; then
        echo "update.sh: KPM could not install it (its output: /tmp/grimoire-update.log)"
        tail -n 20 /tmp/grimoire-update.log > "$ROOT/.update-failed" 2>/dev/null
    fi
    upd_feeds_out > /dev/null 2>&1
    rm -rf "$LOCAL"
    cat /tmp/grimoire-update.log 2>/dev/null
    if [ -n "$hosted" ]; then
        echo "update.sh: KOReader started Grimoire; it opens the new one next time"
        exit 0
    fi
    exec "$KPM" launch grimoire
}

case "${1:-}" in
check) shift; upd_check "$@" ;;
install) shift; upd_install "$@" ;;
*) echo "usage: update.sh check preview|stable | install PID [hosted]" >&2; exit 2 ;;
esac
