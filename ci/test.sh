set -eu
umask 077
base=$PWD
case ${ZYME:-} in
    /*) ;;
    *) ZYME="$base/${ZYME:-target/release/wtn-zyme}" ;;
esac
export ZYME
test -x "$ZYME"
src="$base/target/debug/wtn-zyme-source"
test -x "$src"
out="$base/target/evidence"
mkdir -p "$out"
d=$(mktemp -d "${TMPDIR:-/tmp}/zyme-test.XXXXXXXX")
trap 'rm -r "$d"' EXIT
export GITHUB_SHA="${GITHUB_SHA:-$(git rev-parse HEAD)}"
cd "$d"
ln -s "$base/ci" ci
ln -s "$base/perf" perf
physical=$(pwd -P)
export GITHUB_JOB=z0 GITHUB_STEP_SUMMARY="$physical/summary" GITHUB_ENV="$physical/env"
"$src" 13 108 cost >"$out/cost-test.json"
