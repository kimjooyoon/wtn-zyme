set -eu
umask 077
case "$#" in 2) ;; 3) test "$3" = emit ;; *) exit 2 ;; esac
z=${ZYME:-target/release/wtn-zyme}
catalog=src/agent/context/tasks/catalog.json
pin=ci/trial-pin.json
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-pin.XXXXXXXX")
trap 'rm -r "$d"' EXIT
sh ci/record.sh "$1" trial >"$d/receipt"
rev=$(jq -er --arg rev "$2" 'select(.source[0]==$rev and .record.frames.v==1)|.source[0]' "$d/receipt")
git --no-replace-objects merge-base --is-ancestor "$rev" HEAD
"$z" 20 view "$catalog" /install >"$d/entry"
old=$(jq -er '.[4].argv[5]|select(test("^[0-9a-f]{40}$"))' "$d/entry")
git --no-replace-objects merge-base --is-ancestor "$old" "$rev"
git --no-replace-objects show "$rev:$catalog" >"$d/catalog"
jq -ecSj --arg rev "$rev" --slurpfile from "$d/catalog" '
  .[4]|.argv[5]=$rev|select(.==($from[0].install|.argv[5]=$rev))' "$d/entry" >"$d/next"
digest=$(shasum -a 256 <"$d/next" | cut -d' ' -f1)
jq -ec --arg sha "$digest" '.record.frames as $f |
  {v:1,source,artifact,read_set,descriptor:$sha,transcript:$f.sha256,lf_B:$f.lf_B,sessions:$f.sessions}' "$d/receipt" >"$d/proof"
if [ "${3-}" = emit ] && [ "$old" != "$rev" ]; then
    git --no-replace-objects diff --quiet HEAD -- "$catalog" "$pin" "ci/inputs/$catalog.z" "ci/inputs/$pin.z"
    "$z" 20 emit "$pin" <"$d/proof" >"$d/edge"
    "$z" 20 set "$catalog" /install/argv/5 str "$rev" >"$d/select"
fi
"$z" 20 view "$catalog" /install >"$d/actual"
"$z" 20 view "$pin" >"$d/seal"
jq -nce --slurpfile next "$d/next" --slurpfile actual "$d/actual" --slurpfile seal "$d/seal" --slurpfile proof "$d/proof" '
  select($next[0]==$actual[0][4] and $proof[0]==$seal[0][4])|
  [$proof[0].source,$proof[0].descriptor,$proof[0].transcript]'
