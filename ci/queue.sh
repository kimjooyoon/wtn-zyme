set -eu
umask 077
out=target/evidence
mkdir -p "$out"
cargo build --locked --bin wtn-zyme --example wtn-zyme-trial --example trial-frames
z=target/debug/wtn-zyme
sh ci/author.sh "$z" "$out/45.json"
sh ci/record-set-test.sh
ZYME="$z" ZYME_PHASE='sh ci/source.sh target/evidence/62.json original' sh ci/observe.sh 161 graph.original
ZYME="$z" target/debug/wtn-zyme-source 13 71 1 >"$out/bundle-gate.json"
ZYME="$z" target/debug/wtn-zyme-source 13 22 1 >"$out/stream-gate.json"
ZYME="$z" ZYME_PHASE='sh ci/checkpoint.sh target/evidence >target/evidence/checkpoint.json' sh ci/observe.sh 162 graph.execution
sh ci/fixtures.sh run "$out" >"$out/fixtures.json"
jq -ce '[.suite.ids,.suite.cases,.overlap,.suite.promote]' "$out/fixtures.json"
jq -ce '.execution | [.vectors.accepted,.vectors.rejected,.crash.comparisons,.crash.equalities,.spans.cuts,.spans.replies,.original.cases,.original.wtn_calls,.original.zyme_calls]' "$out/checkpoint.json"
jq -ce '[.step,.linked,.restart.cuts,.promote,.batch,(.checks|length)]' "$out/checkpoint.json"
"$z" 20 audit trial >"$out/54.json" || { cat "$out/54.json"; exit 1; }
sh ci/trial.sh target/debug/examples/wtn-zyme-trial >"$out/53.json"
jq -ce '.[2:4]' "$out/53.json"
sh ci/trial-grid.sh target/debug/examples/wtn-zyme-trial >target/trial-grid
target/debug/examples/trial-frames target/debug/examples/wtn-zyme-trial >target/trial-frames
jq -ce -f ci/trial-frames.jq target/trial-frames >/dev/null
jq -ce --slurpfile frames target/trial-frames 'select(($frames|length)==1)|.frames=$frames[0]' target/trial-grid >"$out/58.json"
jq -ce '.each' "$out/58.json"
if [ "${1-}" = native ]; then
    exec cargo test --locked
fi
rev=$(git rev-parse HEAD)
pin=$(shasum -a 256 Cargo.lock | cut -d' ' -f1)
host=$(sh ci/arm.sh target)
test "$host" = "$(rustc -vV | awk '/^host:/ {print $2}')"
env_pin=$(printf '%s\n' "$host" "$(rustc -V)" "${RUSTFLAGS:-}" | shasum -a 256 | cut -d' ' -f1)
root=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-queue.XXXXXXXX")
trap 'rm -r "$root"' EXIT
export ZYME_QUEUE_ROOT="$root/state"
printf '[62]\n' | "$z" 0 | jq -ce '.[1].classes[0][2]' >"$root/targets"
printf '%s\n' tests/*.rs | sed 's|^tests/||;s/\.rs$//' | LC_ALL=C sort >"$root/suites"
jq -r 'sort[]' "$root/targets" | cmp - "$root/suites"
jq -c --arg head "$rev" --arg l "$pin" --arg e "$env_pin" '
    to_entries[] | ["put", (if .value=="checks" then 2 else 1 end),1,$head,[$l,$e],[.key]]' "$root/targets" >"$root/tickets"
while IFS= read -r ticket; do
    printf '%s\n' "$ticket" | "$z" 18 > /dev/null
done <"$root/tickets"
ZYME_TICKET=$(printf '["next"]\n' | "$z" 18 | jq -er --slurpfile targets "$root/targets" '
    .[0] | select(.[2][3]==[range($targets[0]|length)] and (.[2][4]|length)==($targets[0]|length)) | .[1]')
export ZYME_TICKET
ZYME_PHASE='target/debug/wtn-zyme 18 "$ZYME_TICKET" > target/evidence/37.json' sh ci/observe.sh 160 test
jq -e --arg hash "$ZYME_TICKET" --arg sha "$rev" '.[1]==$hash and .[2][1]==$sha and .[3]=="passed"' "$out/37.json" >/dev/null
printf '[]\n' | "$z" 18 | jq -ce 'select(.[0]==[0,null,1,0])'
