set -eu
case "${1:-0}" in
    0) profile=dev; mode=debug; opt=0 ;;
    1) profile=release; mode=release; opt=3 ;;
    *) exit 2 ;;
esac
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-lanes.XXXXXXXX")
trap 'rm -r "$out"' EXIT
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
here=proof/induction/lanes
build proof Machine Validation Wire Closure Layout
build "$here" Mask Projection Retire LaneBatch Interleave LaneProof FaultOrder
cargo build --locked --quiet --lib --profile "$profile" --target-dir "$out/rust"
lib="$out/rust/$mode"
set -- "$lib"/deps/libserde_json-*.rlib
test "$#" -eq 1
serde_json=$1
set --
if test "$mode" = release; then
    set -- -Clto=thin -Ccodegen-units=1 -Cembed-bitcode=yes
fi
LANE_ARM="$PWD/src/kernel/arm.rs" rustc --edition 2024 -Dwarnings -Ctarget-cpu=native \
    -Copt-level="$opt" -Coverflow-checks=yes "$@" -L "dependency=$lib/deps" --extern "serde_json=$serde_json" \
    --extern "wtn_zyme=$lib/libwtn_zyme.rlib" "$here/runner.rs" -o "$out/runner"
LANE_CASES="$out/LiveLanes.lean" "$out/runner" > "$out/report.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$out/LiveLanes.lean" >&2
cat "$out/report.json"
