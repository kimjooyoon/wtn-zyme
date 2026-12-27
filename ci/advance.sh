set -eu
umask 077
test "$#" = 2
case "$1/$2" in *[!0-9/]*|/*|*/|*/*/*) exit 2 ;; esac
test "$1" != "$2"
stage=$(mktemp -d "${TMPDIR:-/tmp}/zyme-advance.XXXXXXXX")
trap 'rm -r -- "$stage"' EXIT
trap 'exit 1' HUP INT TERM
sh ci/record.sh "$1" set >"$stage/base"
sh ci/record.sh "$2" candidate >"$stage/head"
git --no-replace-objects ls-remote --refs https://github.com/kimjooyoon/wtn-zyme.git refs/heads/main refs/heads/native/check >"$stage/refs"
base=$(awk '$2=="refs/heads/main"{print $1}' "$stage/refs")
head=$(awk '$2=="refs/heads/native/check"{print $1}' "$stage/refs")
test -n "$base" && test -n "$head"
git --no-replace-objects merge-base --is-ancestor "$base" "$head"
jq -L ci -cse --arg base "$base" --arg head "$head" -f ci/advance.jq "$stage/base" "$stage/head" >"$stage/out"
cat "$stage/out"
jq -e '.eligible==true and .dispatch==false' "$stage/out" >/dev/null
