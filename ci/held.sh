set -eu
umask 077
out=target/evidence
mkdir -p "$out"
d=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-held.XXXXXXXX")
trap 'rm -r "$d"' EXIT
export ZYME_QUEUE_ROOT="$d/state"
unset WTN
spec=ecosystem/equivalence/order
case "${1:-held}" in
    held) kind=2; entry=held; file=held; modes='20 21'; id=1280; result=39 ;;
    confirm)
        kind=3; entry=confirm; file=confirm.cases; id=1281; result=40
        case "$*" in
            confirm) modes='22 23' ;;
            'confirm 24') modes=24 ;;
            'confirm 25') modes=25 ;;
            *) exit 2 ;;
        esac ;;
    *) exit 2 ;;
esac
sh ci/native.sh sources
sh ci/native.sh verify
host=$(sh ci/arm.sh target)
sh ci/arm.sh identity >"$out/21.json"
sh ci/native.sh deps
for name in direct "$file";do
    rev=$(jq -er '.source|select(test("^[0-9a-f]{40}$"))' "$spec/received.$name.json")
    git -C ../wtn fetch -q --no-tags --depth=1 https://github.com/kimjooyoon/wtn.git "$rev"
    mkdir "$d/$name"
    git -C ../wtn archive --format=tar --output="$d/wtn.tar" "$rev"
    tar -xf "$d/wtn.tar" -C "$d/$name"
    cargo fetch --locked --target "$host" --manifest-path "$d/$name/Cargo.toml"
done
cargo build --locked --bin wtn-zyme
z=target/debug/wtn-zyme
rev=$(git rev-parse HEAD)
set -- ci/peers.json "$spec/received.direct.json" "$spec/received.$file.json" "$spec/received.cases.json" "$out/21.json"
if [ "$modes" = 25 ]; then
    set -- "$@" "$spec/received.follow.json" "$spec/received.follow.cases.json" "$spec/received.sequence.json" "$spec/received.sequence.cases.json"
fi
pins=$(shasum -a 256 "$@" | shasum -a 256|cut -d' ' -f1)
for k in $modes;do
    jq -nc --arg sha "$rev" --arg pin "$pins" --argjson id "$k" --argjson kind "$kind" '["put", $id, $kind, $sha,[$pin],[$id]]' | "$z" 18 >/dev/null
done
group=$(printf '%s\n' $modes | jq -cs '.')
ZYME_TICKET=$(printf '["next"]\n'|"$z" 18 | jq -er --argjson group "$group" '.[0]|select(.[2][3]==$group and (.[2][4]|length)==($group|length))|.[1]')
ZYME_OUT="$out/$result.json"
export ZYME_TICKET ZYME_OUT
ZYME_PHASE='target/debug/wtn-zyme 18 "$ZYME_TICKET" >"$ZYME_OUT"' sh ci/observe.sh "$id" "$entry"
jq -ce --arg sha "$rev" --arg hash "$ZYME_TICKET" --argjson group "$group" --argjson kind "$kind" '
  select(.[1]==$hash and .[2][0]==$kind and .[2][1]==$sha and .[3]=="passed" and (.[4]|map(.[0]))==$group and (.[4]|map(.[2:4])|unique|length)==1)|
  [.[1],.[4][0][2],(.[4]|map(.[0:2])),[.[4][]|.[4].metrics[]?]]' "$ZYME_OUT"
