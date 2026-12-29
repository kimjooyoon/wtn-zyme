set -eu
umask 077
out=target/evidence
mkdir -p "$out"
z=target/debug/wtn-zyme
src=target/debug/wtn-zyme-source
queue_prepare() {
    : >"$out/queue.jsonl"
    : >"$out/trial.jsonl"
    cargo build --locked --bin wtn-zyme --example wtn-zyme-trial --example trial-frames
    sh ci/author.sh "$z" "$out/45.json"
    sh ci/record-set-test.sh
}
timed() {
    key=$1
    label=$2
    shift 2
    ZYME_QUEUE_TRACE=1 sh ci/observe.sh "$key" "$label" "$out/trial.jsonl" "$@"
}
queue_step() {
    case "$1" in
        prepare) queue_prepare ;;
        audit) timed 168 trial.audit "$z" 20 audit trial >"$out/54.json" || { cat "$out/54.json"; exit 1; } ;;
        frames)
            cargo test --locked --example trial-frames
            timed 169 trial.frames target/debug/examples/trial-frames target/debug/examples/wtn-zyme-trial >target/trial-frames ;;
        compiler) timed 170 trial.compiler sh ci/source.sh build ;;
        feedback) timed 171 trial.feedback "$src" 13 53 >"$out/53.json" ;;
        matrix) timed 172 trial.matrix "$src" 13 57 >target/trial-grid ;;
        protocol) timed 173 trial.protocol "$src" 13 58 >"$out/58.json" ;;
        route) timed 174 trial.route "$src" 13 108 route >"$out/route-check.json" ;;
        cost)
            if [ "${GITHUB_REF:-}" = refs/heads/native/check ]; then
                timed 175 trial.cost env ZYME="$z" sh ci/test.sh
            fi ;;
        graph) queue_graph ;;
        checkpoint) queue_checkpoint ;;
        fixtures) timed 176 trial.fixtures sh ci/fixtures.sh run "$out" >"$out/fixtures.json" ;;
        trial) timed 177 trial.preview "$src" 13 54 ;;
        suite) queue_suite ;;
        *) exit 2 ;;
    esac
}
queue_graph() {
    export ZYME_QUEUE_TRACE=1
    ZYME="$z" ZYME_PHASE='sh ci/source.sh target/evidence/62.json original' sh ci/observe.sh 161 graph.original
}
queue_checkpoint() {
    export ZYME_QUEUE_TRACE=1
    ZYME="$z" target/debug/wtn-zyme-source 13 71 1 >"$out/bundle-gate.json"
    ZYME="$z" target/debug/wtn-zyme-source 13 22 1 >"$out/stream-gate.json"
    ZYME="$z" ZYME_PHASE='sh ci/checkpoint.sh target/evidence >target/evidence/checkpoint.json' sh ci/observe.sh 162 graph.execution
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
    policy=queue-main
    if [ "${GITHUB_REF:-}" = refs/heads/native/check ]; then policy=queue-branch; fi
    "$src" 13 108 "$policy" <"$out/queue.jsonl" >"$out/queue-times.json"
}
test "$#" -le 1
part=${1:-${ZYME_QUEUE_STAGE:-all}}
case "$part" in
    all|native)
        for stage in prepare audit frames compiler feedback matrix protocol route cost graph checkpoint fixtures trial; do
            queue_step "$stage"
        done
        unset ZYME_QUEUE_TRACE
        if [ "$part" = native ]; then
            exec cargo test --locked --no-fail-fast
        fi
        queue_suite ;;
    *) queue_step "$part" ;;
esac
