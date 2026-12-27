set -eu
umask 077
unset CDPATH
export LC_ALL=C
ci=$(cd "$(dirname "$0")" && pwd)
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
test -x "$ZYME"
d=$(mktemp -d "$ci/../.zyme-bundle.XXXXXXXX")
trap 'find "$d" -type f -delete; find "$d" -depth -type d -empty -delete' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
export TMPDIR="$d"
cp "$ci/vectors.jsonl" vectors
pin=daf564d4fbfece09c3cd4ce2e4db51b650e879874206ab36c17a0c4d0ee7d8bb
test "$(shasum -a 256 <vectors | cut -d' ' -f1)" = "$pin"
jq -cse -L "$ci" 'include "bundle-check"; cases' vectors >cases
jq -ce -L "$ci" 'include "bundle-check"; program' cases >requests
env -i HOME="$d" TMPDIR="$d" PATH=/usr/bin:/bin LC_ALL=C "$ZYME" 0 <requests >replies
jq -RseSc -L "$ci" --slurpfile c cases --arg pin "$pin" '
  include "bundle-check";
  responses | verify($c[0];$pin)' replies
