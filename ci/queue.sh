set -eu
umask 077
out=target/evidence
mkdir -p "$out"
z=target/debug/wtn-zyme
queue_prepare() {
    cargo build --locked --bin wtn-zyme --example wtn-zyme-trial --example trial-frames
    sh ci/author.sh "$z" "$out/45.json"
    sh ci/record-set-test.sh
}
queue_graph() {
    export ZYME_QUEUE_TRACE=1
    : >"$out/queue.jsonl"
    ZYME="$z" ZYME_PHASE='sh ci/source.sh target/evidence/62.json original' sh ci/observe.sh 161 graph.original
}
queue_checkpoint() {
    export ZYME_QUEUE_TRACE=1
    ZYME="$z" target/debug/wtn-zyme-source 13 71 1 >"$out/bundle-gate.json"
    ZYME="$z" target/debug/wtn-zyme-source 13 22 1 >"$out/stream-gate.json"
    ZYME="$z" ZYME_PHASE='sh ci/checkpoint.sh target/evidence >target/evidence/checkpoint.json' sh ci/observe.sh 162 graph.execution
}
queue_trial() {
    sh ci/fixtures.sh run "$out" >"$out/fixtures.json"
    "$z" 20 audit trial >"$out/54.json" || { cat "$out/54.json"; exit 1; }
    target/debug/wtn-zyme-source 13 53 >"$out/53.json"
    target/debug/wtn-zyme-source 13 54
    target/debug/wtn-zyme-source 13 57 >target/trial-grid
    target/debug/examples/trial-frames target/debug/examples/wtn-zyme-trial >target/trial-frames
    target/debug/wtn-zyme-source 13 58 >"$out/58.json"
    target/debug/wtn-zyme-source 13 108 route >"$out/route-check.json"
    if [ "${GITHUB_REF:-}" = refs/heads/native/check ]; then
        ZYME="$z" sh ci/test.sh
    fi
}
queue_suite() {
    rev=$(git rev-parse HEAD)
    pin=$(shasum -a 256 Cargo.lock | cut -d' ' -f1)
    host=$(sh ci/arm.sh target)
    test "$host" = "$(rustc -vV | awk '/^host:/ {print $2}')"
    env_pin=$(printf '%s\n' "$host" "$(rustc -V)" "${RUSTFLAGS:-}" | shasum -a 256 | cut -d' ' -f1)
    root=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-queue.XXXXXXXX")
    trap 'rm -r "$root"' EXIT
    export ZYME_QUEUE_ROOT="$root/state"
    ZYME_TICKET=$("$z" 18 1 "$rev" "$pin" "$env_pin")
    export ZYME_TICKET
    ZYME_QUEUE_TRACE=1 ZYME_PHASE='target/debug/wtn-zyme 18 "$ZYME_TICKET" > target/evidence/37.json' sh ci/observe.sh 160 test
    "$z" 18 2 "$ZYME_TICKET" "$rev" <"$out/37.json"
    target/debug/wtn-zyme-source 13 108 queue-check <"$out/queue.jsonl" >"$out/queue-times.json"
}
test "$#" -le 1
part=${1:-${ZYME_QUEUE_STAGE:-all}}
case "$part" in
    all|native)
        queue_prepare
        queue_graph
        queue_checkpoint
        unset ZYME_QUEUE_TRACE
        queue_trial
        if [ "$part" = native ]; then
            exec cargo test --locked --no-fail-fast
        fi
        queue_suite ;;
    prepare) queue_prepare ;;
    graph) queue_graph ;;
    checkpoint) queue_checkpoint ;;
    trial) queue_trial ;;
    suite) queue_suite ;;
    *) exit 2 ;;
esac
