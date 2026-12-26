set -eu
case "${1:-0}" in
    0) profile=dev; mode=debug ;;
    1) profile=release; mode=release ;;
    *) exit 2 ;;
esac
case "${2:-}" in
    ''|[0-8]) ;;
    *) exit 2 ;;
esac
test "$#" -le 2 || exit 2
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-identification.XXXXXXXX")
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
here=proof/induction/identification
cp Cargo.lock "$out/Cargo.lock"
cat Cargo.toml > "$out/Cargo.toml"
printf '\n[[bin]]\nname="identification"\npath="probe.rs"\n' >> "$out/Cargo.toml"
mkdir -p "$out/frozen"
cp -R src "$out/frozen/"
for dir in proof proof/induction/lanes proof/induction/affine proof/induction/refine "$here"; do
    mkdir -p "$out/frozen/$dir"
    cp "$dir"/*.lean "$out/frozen/$dir/"
done
cp "$here/runner.rs" "$here/scope.json" "$out/frozen/$here/"
for file in abi.json std.json protocol.json streams/target.json ci/ops.json ci/6.json \
    ecosystem/modules.json ecosystem/protocol.json ecosystem/jobs.json; do
    mkdir -p "$out/frozen/$(dirname "$file")"
    cp "$file" "$out/frozen/$file"
done
calls="$out/frozen/src/agent/context/calls.rs"
awk '
    { print }
    /let p = (bank|local)\.product\(&json!\(\[1, 0, .*body\]\)\)\?;/ {
        print "    crate::witness::capture(&p.src);"
        seen++
    }
    END { if (seen != 2) exit 1 }
' "$calls" > "$out/calls.rs"
mv "$out/calls.rs" "$calls"
cat >> "$out/frozen/src/agent/context.rs" <<'RUST'
impl Agent {
    pub(crate) fn identified(&self, id: u64) -> (&Plan, &[Value]) {
        let rec = self.context.as_ref().unwrap().record(&Value::from(id)).unwrap();
        match &rec.retained {
            Retained::Program(p) => (&p.plan, &p.examples),
            _ => unreachable!(),
        }
    }
}
RUST
printf '\npub(crate) fn coefficients(k: &Kernel) -> Option<(u64,u64)> { k.linear }\n' >> "$out/frozen/src/kernel.rs"
printf '%s\n' 'include!(env!("IDENTIFY_LIB"));' 'include!(env!("IDENTIFY_RUNNER"));' > "$out/probe.rs"
cd "$out/frozen"
build proof Machine Validation Wire Closure Layout
build proof/induction/lanes Mask Projection Retire LaneBatch Interleave LaneProof
build proof/induction/affine AffineForm AffineFold Consumed Classifier TwoPoints Fused
build proof/induction/refine Review Progress Verified
build "$here" Interpolation Eligibility Identification Exclusion IdentifyAudit Trials
export IDENTIFY_LIB="$out/frozen/src/lib.rs"
export IDENTIFY_RUNNER="$PWD/$here/runner.rs"
export IDENTIFY_CASES="$out/LiveIdentification.lean"
cargo rustc --locked --manifest-path "$out/Cargo.toml" --quiet --target-dir "$out/rust" --bin identification --profile "$profile" -- -Dwarnings
"$out/rust/$mode/identification" "${2:-}" > "$out/report.json"
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$IDENTIFY_CASES" >&2
cat "$out/report.json"
