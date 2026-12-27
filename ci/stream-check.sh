set -eu
umask 077
unset CDPATH
export LC_ALL=C
ci=$(cd "$(dirname "$0")" && pwd)
case "$ZYME" in /*) ;; *) ZYME="$PWD/$ZYME" ;; esac
test -x "$ZYME"
d=$(mktemp -d "$ci/../.zyme-stream.XXXXXXXX")
trap 'find "$d" -type f -delete; find "$d" -depth -type d -empty -delete' EXIT
trap 'exit 1' HUP INT TERM
cd "$d"
export TMPDIR="$d"
digest() {
    sum=$(shasum -a 256 <"$1")
    printf '%s\n' "$sum" | cut -d' ' -f1
}
session() {
    mkdir "$1"
    (cd "$1" && env -i HOME="$PWD" TMPDIR="$PWD" LC_ALL=C PATH=/usr/bin:/bin "$ZYME" 0) \
        <"$1.in" >"$1.out"
}
cp "$ci/vectors.jsonl" vectors
test "$(digest vectors)" = daf564d4fbfece09c3cd4ce2e4db51b650e879874206ab36c17a0c4d0ee7d8bb
jq -cse -L "$ci" 'include "stream-check"; suite' vectors >spec
jq -je -L "$ci" 'include "stream-check"; wire(false)' spec >direct.in
jq -je -L "$ci" 'include "stream-check"; wire(true)' spec >padded.in
jq -re 'select(.name=="session")|.text' spec >alone.in
session alone
session padded
session direct
cmp padded.out direct.out >&2
jq -RsecS -L "$ci" --slurpfile spec spec --rawfile alone alone.out \
    --arg input "$(digest direct.in)" --arg output "$(digest direct.out)" '
  include "stream-check";
  result($spec;$alone)+{sha256:{$input,$output}}' direct.out
