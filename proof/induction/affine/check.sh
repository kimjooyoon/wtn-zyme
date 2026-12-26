set -eu
case "${1:-0}" in
    0) profile=dev; mode=debug ;;
    1) profile=release; mode=release ;;
    *) exit 2 ;;
esac
case "${2:-}" in
    ''|[0-9]|1[0-9]|20) ;;
    *) exit 2 ;;
esac
test "$#" -le 2 || exit 2
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-affine.XXXXXXXX")
out=$(cd "$out" && pwd)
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
here=proof/induction/affine
cp Cargo.lock "$out/Cargo.lock"
cat Cargo.toml > "$out/Cargo.toml"
printf '\n[[bin]]\nname="affine"\npath="probe.rs"\n' >> "$out/Cargo.toml"
mkdir -p "$out/frozen"
cp -R src "$out/frozen/"
for dir in proof proof/induction/lanes "$here"; do
    mkdir -p "$out/frozen/$dir"
    cp "$dir"/*.lean "$out/frozen/$dir/"
done
cp "$here/runner.rs" "$here/scope.json" "$out/frozen/$here/"
for file in abi.json std.json protocol.json streams/target.json ci/ops.json ci/6.json \
    ecosystem/modules.json ecosystem/protocol.json ecosystem/jobs.json; do
    mkdir -p "$out/frozen/$(dirname "$file")"
    cp "$file" "$out/frozen/$file"
done
printf '\npub(crate) fn affine_probe(k: &Kernel) -> Option<(u64,u64)> { k.linear }\n' >> "$out/frozen/src/kernel.rs"
printf '%s\n' 'include!(env!("AFFINE_LIB"));' 'include!(env!("AFFINE_RUNNER"));' > "$out/probe.rs"
cd "$out/frozen"
build proof Machine Validation Wire Closure Layout
build proof/induction/lanes Mask Projection Retire LaneBatch Interleave LaneProof
build "$here" AffineForm AffineFold Consumed Classifier TwoPoints Fused AffineAudit Capture
export AFFINE_LIB="$out/frozen/src/lib.rs"
export AFFINE_RUNNER="$PWD/$here/runner.rs"
export AFFINE_CASES="$out/AffineCases.lean"
cargo rustc --locked --manifest-path "$out/Cargo.toml" --quiet --target-dir "$out/rust" --bin affine --profile "$profile" -- -Dwarnings
"$out/rust/$mode/affine" "${2:-}" > "$out/report.json"
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$AFFINE_CASES" >&2
cat "$out/report.json"
