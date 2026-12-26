set -eu
umask 077
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in ''|[0-9]|[1-5][0-9]|6[0-3]) ;; *) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/rewardsession
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-rewardsession.XXXXXXXX")
trap 'rm -r "$out"' EXIT
out=$(cd "$out" && pwd -P)
digest() {
    shasum -a 256 "$1" | cut -d' ' -f1
}
binary=$(jq -er '.source.binary|select(test("^[0-9a-f]{64}$"))' "$here/scope.json")
if test -n "${WTN_CANDIDATE:-}"; then
    cp "$WTN_CANDIDATE" "$out/host"
    test "$(digest "$out/host")" = "$binary"
    READ_HOST="$out/host"
else
    for repo in lines wtn; do
        pin=$(jq -er --arg repo "$repo" '.source[$repo]|select(test("^[0-9a-f]{40}$"))' "$here/scope.json")
        mkdir "$out/$repo"
        git -C "../$repo" --no-optional-locks --no-replace-objects archive --format=tar --output="$out/$repo.tar" "$pin"
        tar -xf "$out/$repo.tar" -C "$out/$repo"
    done
    jq -er '.files|to_entries[]|[.key,.value]|@tsv' "$here/scope.json" > "$out/files"
    while read -r relative expected; do
        case "$relative" in *..*) exit 2 ;; wtn/src/*.rs|lines/src/*.rs) ;; *) exit 2 ;; esac
        cp "../$relative" "$out/$relative"
        test "$(digest "$out/$relative")" = "$expected"
    done < "$out/files"
    sed '/^source = "git+https:\/\/github.com\/kimjooyoon\/lines#/d' "$out/wtn/Cargo.lock" > "$out/lock"
    mv "$out/lock" "$out/wtn/Cargo.lock"
    cargo build --quiet --locked --offline --manifest-path "$out/wtn/Cargo.toml" --bin wtn --profile agent \
        --config "patch.\"https://github.com/kimjooyoon/lines\".lines.path=\"$out/lines\"" \
        --target-dir "${CARGO_TARGET_DIR:-target}/proof-rewardsession-$pin"
    READ_HOST=$(cd "${CARGO_TARGET_DIR:-target}/proof-rewardsession-$pin/agent" && pwd -P)/wtn
fi
test -x "$READ_HOST"
export READ_HOST
frame=$(jq -er '.source.frame' "$here/scope.json")
test "$(digest "$frame")" = "$(jq -er '.source.frame_sha256' "$here/scope.json")"
cargo build --quiet --offline --locked --manifest-path "$here/../rewardrestart/Cargo.toml" --bin reward-session --target-dir "${CARGO_TARGET_DIR:-target}" --message-format=json-render-diagnostics > "$out/build"
runner=$(jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="reward-session") | .executable | strings] | unique | select(length==1) | .[0]' "$out/build")
test -x "$runner"
if test "$level" = 1; then export TRACE_SESSION="$out/LiveSession.lean"; else unset TRACE_SESSION; fi
TMPDIR="$out" "$runner" "${2:-}" > "$out/report.json"
jq -e --slurpfile spec "$here/scope.json" '.rust==$spec[0].rust' "$out/report.json" > /dev/null
if test "$level" = 0; then
    cat "$out/report.json"
    exit 0
fi
CARGO_NET_OFFLINE=true sh ci/rewards/build.sh "$out" --bin reward-read
READ_CASES="$out/LiveRead.lean" "$out/reward-read" > "$out/receipt.json"
jq -e --slurpfile spec proof/induction/rewardread/scope.json '.rust==$spec[0].rust' "$out/receipt.json" > /dev/null
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
set -- Latch SessionTrace Counterexamples
for unit in "$@"; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -o '``[a-zA-Z0-9_]*' "$here/RewardSessionAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$TRACE_SESSION" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$TRACE_SESSION" | cut -c3- | cmp - "$out/live"
test "$(grep -c '^  ⟨' "$TRACE_SESSION")" = "$(jq -er '.rust.cases' "$here/scope.json")"
build proof/ledger Book Transitions Assets
build proof/induction/rewards Rewards
build proof Machine Validation Wire Closure
build proof/induction/snapshot Slot Quote
build proof/induction/rewardread Policy Routing Circuit RewardReadAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" -o "$out/LiveRead.olean" "$out/LiveRead.lean" >&2
build "$here" "$@" RewardSessionAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$TRACE_SESSION" >&2
count() {
    awk 'END {print NR}' "$1"
}
awk -v n="$(count "$out/static")" -v m="$(count "$out/live")" '{sub(/}$/, ""); print $0 ",\"kernel\":{\"theorems\":" n ",\"live\":" m "}}"}' "$out/report.json"
