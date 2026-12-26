set -eu
case "${1:-0}" in
    0) profile=dev; mode=debug ;;
    1) profile=release; mode=release ;;
    *) exit 2 ;;
esac
case "${2:-}" in
    *[!0-9]*) exit 2 ;;
esac
test "$#" -le 2
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-reuse.XXXXXXXX")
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
here=proof/induction/reuse
build proof Machine Validation Wire Closure Layout
build proof/induction/lanes Mask Projection Retire LaneBatch Interleave LaneProof
build "$here" Pool Assign FirstPass Registers BankProof PackedPlan
cp Cargo.lock "$out/Cargo.lock"
cat Cargo.toml > "$out/Cargo.toml"
printf '\n[[bin]]\nname="reuse"\npath="probe.rs"\n' >> "$out/Cargo.toml"
mkdir "$out/frozen" "$out/ci" "$out/streams"
cp ci/7.json "$out/ci/"
cp streams/1.json "$out/streams/"
cp -R src "$out/frozen/"
for resource in abi.json std.json protocol.json streams/target.json ci/ops.json ci/6.json \
    proof/Machine.lean proof/Validation.lean proof/Wire.lean proof/Closure.lean \
    ecosystem/modules.json ecosystem/protocol.json ecosystem/jobs.json; do
    mkdir -p "$out/frozen/$(dirname "$resource")"
    cp "$resource" "$out/frozen/$resource"
done
kernel="$out/frozen/src/kernel.rs"
sed -n '/^fn layout(p: &Plan)/,/^}/p' "$kernel" > "$out/layout.rs"
test -s "$out/layout.rs"
printf '\ninclude!(env!("REUSE_OBSERVER"));\n' >> "$kernel"
export REUSE_LIB="$out/frozen/src/lib.rs"
export REUSE_OBSERVER="$PWD/$here/observe.rs"
export REUSE_CASES="$out/Cases.lean"
export REUSE_RUNNER="$PWD/$here/runner.rs"
sed '/^    for root in /,/^    }/d' "$out/layout.rs" > "$out/unpinned.rs"
sed '/^        if x != u64::from(y) {$/,/^        }$/c\
        retire(y as usize);
' "$out/layout.rs" > "$out/double.rs"
export REUSE_UNPINNED="$out/unpinned.rs"
export REUSE_DOUBLE="$out/double.rs"
printf '%s\n' 'include!(env!("REUSE_LIB"));' 'include!(env!("REUSE_RUNNER"));' > "$out/probe.rs"
cargo rustc --locked --manifest-path "$out/Cargo.toml" --quiet --target-dir "$out/rust" --bin reuse --profile "$profile" -- -Dwarnings
"$out/rust/$mode/reuse" "${2:-}" > "$out/report.json"
lean "$toolchain" -DwarningAsError=true -R "$out" "$REUSE_CASES" >&2
cat "$out/report.json"
