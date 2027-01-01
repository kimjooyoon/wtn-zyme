set -eu
umask 077
test "$#" = 1 || test "$#" = 2
stage=$1
graph=${2-}
base="$stage/ledger-pair"
tool=${ZYME_SOURCE:-target/debug/wtn-zyme-source}
target=${CARGO_TARGET_DIR:-"$PWD/target"}
case "$target" in /*) ;; *) target="$PWD/$target" ;; esac
mkdir "$base"
"$tool" 13 62 >"$base/pins"
while read -r slug repo rev; do
    case "$slug" in
        deals|lines|wtn|formal)
            test "$slug" = "$repo"
            test "$(git -C "$stage/$slug" --no-replace-objects rev-parse HEAD)" = "$rev"
            mkdir "$base/$slug"
            git -C "$stage/$slug" --no-replace-objects archive -o "$base/$slug.tar" "$rev"
            tar -xf "$base/$slug.tar" -C "$base/$slug"
            if [ "$slug" = wtn ]; then
                lock=$(git -C "$stage/$slug" --no-replace-objects rev-parse "$rev:Cargo.lock")
                test "$(git hash-object --no-filters "$base/wtn/Cargo.lock")" = "$lock"
            fi
            ;;
    esac
done <"$base/pins"
mkdir "$base/wtn-zyme"
git --no-replace-objects archive -o "$base/zyme.tar" HEAD
tar -xf "$base/zyme.tar" -C "$base/wtn-zyme"
if [ -n "$graph" ]; then "$tool" 13 62 "$graph" "$(git rev-parse HEAD)" >/dev/null; fi
export CARGO_PROFILE_RELEASE_INCREMENTAL=false CARGO_PROFILE_RELEASE_STRIP=symbols
export RUSTFLAGS="-Ctarget-cpu=native"
phase() {
    key=$1
    label=$2
    shift 2
    if [ -n "$graph" ]; then
        sh ci/observe.sh "$key" "$label" "$base/times" "$@"
    else
        "$@"
    fi
}
bridge=$base/wtn-zyme/bridge/Cargo.toml
shared=
if [ -n "$graph" ] && [ "${GITHUB_ACTIONS:-}" = true ] && [ "${GITHUB_REPOSITORY:-}" = kimjooyoon/wtn-zyme ] && [ "${GITHUB_EVENT_NAME:-}" = push ]; then
    case "${GITHUB_JOB:-}" in
        z0|l0)
            "$tool" 13 92 0 >"$base/manifest"
            mv "$base/manifest" "$bridge"
            shared="$target/evidence/bridge-build.json"
            ;;
    esac
fi
set -- --locked --manifest-path "$bridge" --target-dir "$target" --bin wtn-zyme-bridge --config "$base/wtn-zyme/bridge/sparse.toml" --features sparse-phases
phase 1 bridge.test cargo test -q "$@" native::matched >&2
set -- cargo build -q --release "$@"
if [ -n "$graph" ]; then set -- "$@" --bin wtn-zyme-stage --example zyme-meter --example zyme-heap --message-format=json-render-diagnostics; fi
if [ -n "$shared" ]; then set -- env CARGO_BUILD_BUILD_DIR="$target" "$@"; fi
phase 2 bridge.meter "$@" >"$base/artifacts"
if [ -n "$shared" ]; then "$tool" 13 92 1 "$base/artifacts" "$target" >"$shared"; fi
phase 3 wtn.reference sh ci/ledger-reference.sh "$tool" "$base" "$target"
test "$(git hash-object --no-filters "$base/wtn/Cargo.lock")" = "$lock"
export WTN="$base/verified/wtn" ZYME_BRIDGE="$target/release/wtn-zyme-bridge"
sh ci/arm.sh bin "$WTN"
sh ci/arm.sh bin "$ZYME_BRIDGE"
if [ -n "$graph" ]; then
    export ZYME_STAGE="$target/release/wtn-zyme-stage"
    sh ci/arm.sh bin "$ZYME_STAGE"
    export ZYME_METER="$target/release/examples/zyme-meter"
    export ZYME_HEAP="$target/release/examples/zyme-heap"
    sh ci/arm.sh bin "$ZYME_METER"
    sh ci/arm.sh bin "$ZYME_HEAP"
    export ZYME_LOOKUP="$base/lookup.json"
    sh ci/lookup.sh "$stage" "$target" "$tool" >"$ZYME_LOOKUP"
    set -- "$tool" 13 68 "$graph" "${GITHUB_RUN_ID:-0}" "${GITHUB_RUN_ATTEMPT:-1}" "$base"
    if [ "${ZYME_QUEUE_TRACE:-}" = 1 ]; then
        set -- sh ci/observe.sh 178 ledger.duel "$base/duel.time" "$@"
    fi
    "$@"
fi
