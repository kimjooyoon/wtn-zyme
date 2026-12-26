set -eu
umask 077
out=target/evidence
mkdir -p "$out"
d=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-held.XXXXXXXX")
trap 'rm -r "$d"' EXIT
export ZYME_QUEUE_ROOT="$d/state"
unset WTN
sh ci/native.sh sources
sh ci/native.sh verify
host=$(sh ci/arm.sh target)
sh ci/native.sh deps
for name in direct held;do
    rev=$(jq -er '.source|select(test("^[0-9a-f]{40}$"))' "ecosystem/equivalence/order/received.$name.json")
    git -C ../wtn fetch -q --no-tags --depth=1 https://github.com/kimjooyoon/wtn.git "$rev"
    mkdir "$d/$name"
    git -C ../wtn archive --format=tar --output="$d/wtn.tar" "$rev"
    tar -xf "$d/wtn.tar" -C "$d/$name"
    cargo fetch --locked --target "$host" --manifest-path "$d/$name/Cargo.toml"
done
cargo build --locked --bin wtn-zyme
z=target/debug/wtn-zyme
rev=$(git rev-parse HEAD)
pins=$(cat ci/peers.json ecosystem/equivalence/order/received.direct.json ecosystem/equivalence/order/received.held.json | shasum -a 256|cut -d' ' -f1)
for k in 20 21;do
    jq -nc --arg sha "$rev" --arg pin "$pins" --argjson id "$k" '["put", $id, 2, $sha,[$pin],[$id]]' | "$z" 18 >/dev/null
done
ZYME_TICKET=$(printf '["next"]\n'|"$z" 18 | jq -er '.[0]|select(.[2][3]==[20,21] and (.[2][4]|length)==2)|.[1]')
export ZYME_TICKET
ZYME_PHASE='target/debug/wtn-zyme 18 "$ZYME_TICKET" >target/evidence/39.json' sh ci/observe.sh 1280 held
jq -ce --arg sha "$rev" --arg hash "$ZYME_TICKET" '
  select(.[1]==$hash and .[2][1]==$sha and .[3]=="passed" and (.[4]|map(.[0]))==[20,21] and .[4][0][2:]==.[4][1][2:])|
  [.[1],.[4][0][2],(.[4]|map(.[0:2]))]' "$out/39.json"
