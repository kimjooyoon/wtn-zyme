set -eu
umask 077
d=$1
tool=target/debug/wtn-zyme-source
stage=target/evidence/bridge-build.json
out="$d/build"
dest="$out/release/wtn-zyme-claim"
set -- cargo build --locked --offline --release --manifest-path bridge/claim/Cargo.toml --bin wtn-zyme-claim
case "${GITHUB_ACTIONS:-}/${GITHUB_REPOSITORY:-}/${GITHUB_EVENT_NAME:-}/${GITHUB_JOB:-}" in
    true/kimjooyoon/wtn-zyme/push/z0|true/kimjooyoon/wtn-zyme/push/l0)
        "$tool" 13 92 2 "$stage" >"$d/claim.plan"
        case $("$tool" 13 92 3 "$d/claim.plan") in
            1) out="$PWD/target" ;;
            0) ;;
            *) exit 1 ;;
        esac
        sh ci/observe.sh 7 claim.compile "$d/claim.time" "$@" --target-dir "$out" --message-format=json-render-diagnostics >"$d/claim.rows"
        "$tool" 13 92 4 "$d/claim.plan" "$d/claim.rows" "$out" "$d/claim.time" >target/evidence/claim-build.json
        if [ "$out" != "$d/build" ]; then
            test ! -e "$dest" && test ! -L "$dest" || exit 1
            cp "$out/release/wtn-zyme-claim" "$dest"
            cmp "$out/release/wtn-zyme-claim" "$dest"
        fi
        ;;
    *) "$@" --target-dir "$out" ;;
esac
sh ci/arm.sh bin "$dest"
