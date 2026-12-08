#!/bin/sh
# sign-release.sh KEY FILE...: signs each FILE with the maintainer's Ed25519 private key KEY (a PEM file, as
# `openssl genpkey -algorithm ed25519` writes it), writing FILE.sig beside it: the detached signature, 64 raw
# bytes, over FILE's exact bytes. Each signature is then checked against the keys Grimoire builds in
# (rust/src/maintainer_keys.txt, by tools/release_sig.py), so a key that is not listed signs nothing usable.
#
# Run on the maintainer's Mac only, offline from CI (docs/RELEASING.md, Signing). The key is read from the path
# given and never copied, printed or logged; this script writes nothing but the .sig files.
# OPENSSL: the openssl to use (it must be OpenSSL 3 or newer: pkeyutl -rawin). KEYS (tests only): another key list.
set -u
here=$(cd "$(dirname "$0")" && pwd)
[ $# -ge 2 ] || { echo "usage: sign-release.sh KEY FILE..." >&2; exit 2; }
key=$1
shift
[ -f "$key" ] && [ -r "$key" ] || { echo "sign-release.sh: no readable key at $key" >&2; exit 2; }
case $(uname) in
Darwin) mode=$(stat -f %Lp "$key") ;;
*) mode=$(stat -c %a "$key") ;;
esac
case $mode in
600 | 400) ;;
*) echo "sign-release.sh: warning: $key is mode $mode; a private key should be 600 (chmod 600 $key)" >&2 ;;
esac

# OpenSSL 3 or newer (the system's LibreSSL cannot sign Ed25519 this way).
openssl_ok() {
    v=$("$1" version 2>/dev/null) || return 1
    case $v in "OpenSSL "[3-9]* | "OpenSSL "[1-9][0-9]*) return 0 ;; esac
    return 1
}
ssl=
for c in ${OPENSSL:-} openssl /opt/homebrew/opt/openssl@3/bin/openssl /usr/local/opt/openssl@3/bin/openssl \
    /opt/homebrew/bin/openssl /usr/local/bin/openssl; do
    if openssl_ok "$c"; then
        ssl=$c
        break
    fi
done
[ -n "$ssl" ] || { echo "sign-release.sh: no OpenSSL 3 or newer (set OPENSSL, or brew install openssl@3)" >&2; exit 2; }

status=0
for f in "$@"; do
    [ -f "$f" ] || { echo "sign-release.sh: no file $f" >&2; status=1; continue; }
    rm -f "$f.sig"
    if ! "$ssl" pkeyutl -sign -rawin -inkey "$key" -in "$f" -out "$f.sig.tmp" 2>/dev/null; then
        rm -f "$f.sig.tmp"
        echo "sign-release.sh: OpenSSL could not sign $f with that key (is it an Ed25519 private key?)" >&2
        status=1
        continue
    fi
    mv "$f.sig.tmp" "$f.sig"
    if ! python3 -I "$here/release_sig.py" verify "$f" "$f.sig" ${KEYS:+--keys "$KEYS"}; then
        rm -f "$f.sig"
        echo "sign-release.sh: the signature of $f is not one Grimoire accepts: is the key's line in rust/src/maintainer_keys.txt?" >&2
        status=1
    fi
done
exit $status
