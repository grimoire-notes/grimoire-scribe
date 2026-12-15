#!/bin/sh
# org-roam's view of tests/fixtures/roam/notes against Grimacs's (Grimacs, issue #492; docs/GRIMACS.md section 4).
# Not part of the gate. From the repository's top:
#   sh tools/roam_emacs_check.sh
# It copies the fixture notes to a temporary folder, runs org-roam-db-sync there in `emacs --batch` (org-roam and its
# dependencies from ELPA, default ~/.emacs.d/elpa; HOME a temporary folder too, so nothing of the user's own Emacs
# state is read or written), and diffs its nodes, aliases, tags, refs and id links against the same TSV printed by
# the ignored test roam_dump in rust/tests/test_roam.rs. `.org` files only, unless MD_ROAM_DIR points at an md-roam
# checkout (then md-roam-mode is on in Emacs and `.md` files are compared too).
# Exit 0 when the two agree (or when Emacs or org-roam is missing: skipped, with a note), 1 when they differ.
set -u
top=$(cd "$(dirname "$0")/.." && pwd)
emacs=${EMACS:-emacs}
elpa=${ELPA:-$HOME/.emacs.d/elpa}
if ! command -v "$emacs" >/dev/null 2>&1; then
    echo "roam_emacs_check: skipped (no emacs)"
    exit 0
fi
if ! ls -d "$elpa"/org-roam-2* >/dev/null 2>&1; then
    echo "roam_emacs_check: skipped (no org-roam in $elpa)"
    exit 0
fi
tmp=$(mktemp -d "${TMPDIR:-/tmp}/roam-check.XXXXXX") || exit 1
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/home" "$tmp/db" "$tmp/grimacs" || exit 1
cp -R "$top/tests/fixtures/roam/notes" "$tmp/notes" || exit 1
md=0
if [ -n "${MD_ROAM_DIR:-}" ]; then
    md=1
fi
echo "roam_emacs_check: org-roam $(ls -d "$elpa"/org-roam-2* | head -1 | sed 's|.*/||'), $("$emacs" --version | head -1)"
if ! env -u SSH_AUTH_SOCK HOME="$tmp/home" ELPA="$elpa" "$emacs" --batch -Q -l "$top/tools/roam_emacs_check.el" \
    "$tmp/notes" "$tmp/db" "$tmp/emacs.tsv" >"$tmp/emacs.log" 2>&1; then
    echo "roam_emacs_check: emacs failed:"
    tail -20 "$tmp/emacs.log"
    exit 1
fi
LC_ALL=C sort "$tmp/emacs.tsv" >"$tmp/emacs.sorted"
# (Grimacs's view, from a copy of the same notes, so indexing them can be seen to change nothing)
cp -R "$top/tests/fixtures/roam/notes" "$tmp/grimacs/notes" || exit 1
toolchain=${RUST_BIN:-}
if [ -n "$toolchain" ]; then
    PATH="$toolchain:$PATH"
fi
if ! (cd "$top/rust" && ROAM_DUMP_DIR="$tmp/grimacs/notes" ROAM_DUMP_OUT="$tmp/grimacs.tsv" ROAM_DUMP_MD="$md" \
    CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$top/build/cargo}" cargo test -q --features sim --test test_roam \
    -- --ignored --exact roam_dump >"$tmp/cargo.log" 2>&1); then
    echo "roam_emacs_check: the roam_dump test failed:"
    tail -30 "$tmp/cargo.log"
    exit 1
fi
LC_ALL=C sort "$tmp/grimacs.tsv" >"$tmp/grimacs.sorted"
if ! diff -r "$top/tests/fixtures/roam/notes" "$tmp/grimacs/notes" >/dev/null; then
    echo "roam_emacs_check: indexing changed a note"
    exit 1
fi
n=$(wc -l <"$tmp/emacs.sorted" | tr -d ' ')
if diff -u "$tmp/emacs.sorted" "$tmp/grimacs.sorted" >"$tmp/diff"; then
    echo "roam_emacs_check: the same ($n rows: nodes, aliases, tags, refs, id links)"
    exit 0
fi
echo "roam_emacs_check: org-roam (-) and Grimacs (+) differ:"
cat "$tmp/diff"
exit 1
