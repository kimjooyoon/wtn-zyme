set -eu
umask 077
z=${ZYME:-target/release/wtn-zyme}
test -x "$z"
if [ "${1:-}" = ordered_reuse ]; then
    test "$#" = 2
    exec "$z" 60 ordered_reuse "$2"
fi
out=${1:-target/evidence}
test -d "$out" || exit 0
p=$(mktemp -d "$out/.impact-XXXXXXXX")
trap 'rm -r "$p"' EXIT
rev=${GITHUB_SHA:-$(git rev-parse HEAD)}
"$z" 60 "$out" "$rev" "${GITHUB_RUN_ID:-local}" "${GITHUB_JOB:-local}" >"$p/output"
if [ -s "$p/output" ]; then mv "$p/output" "$out/35.json"; fi
