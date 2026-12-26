set -eu
umask 077
case "${1-}" in ''|*[!0-9]*) exit 2 ;; esac
test "$#" -eq 1
z=${ZYME:-target/release/wtn-zyme}
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-profiles.XXXXXXXX")
trap 'rm -r "$d"' EXIT
ZYME="$z" sh ci/record.sh "$1" delivery >"$d/replay"
jq -ce 'select(.v==2 and (.executed|length)==20 and
    (.profiles|length)==([.executed[]|select(.[1]==3 and .[5])]|length) and
    .dispatch==false and .retry==false and .consumed==false) |
    {v,source,artifact,host,peer,binary,application,executed,profiles}' "$d/replay" >"$d/reads"
"$z" 20 emit src/checks/reads.json <"$d/reads"
