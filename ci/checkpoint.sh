set -eu
umask 077
d=$1
z=${ZYME:-target/debug/wtn-zyme}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/zyme-checkpoint.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
ZYME="$z" "${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 13 61 "$d" >"$tmp/checkpoint.json"
for name in 62 plan gate; do cp "$d/$name.json" "$tmp/"; done
shift
ZYME="$z" sh ci/bulk.sh "$tmp" "$d" "$@"
