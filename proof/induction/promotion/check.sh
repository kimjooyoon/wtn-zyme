set -eu
case "${1:-0}" in
    0) profile=dev; mode=debug ;;
    1) profile=release; mode=release ;;
    *) exit 2 ;;
esac
case "${2:-}" in
    ''|0|1|2|3|4|5|6) ;;
    *) exit 2 ;;
esac
test "$#" -le 2 || exit 2
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-promotion.XXXXXXXX")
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
here=proof/induction/promotion
cp Cargo.lock "$out/Cargo.lock"
cat Cargo.toml > "$out/Cargo.toml"
printf '\n[[bin]]\nname="promotion"\npath="probe.rs"\n' >> "$out/Cargo.toml"
mkdir -p "$out/frozen"
cp -R src "$out/frozen/"
for dir in proof proof/induction/lanes proof/induction/reuse "$here"; do
    mkdir -p "$out/frozen/$dir"
    cp "$dir"/*.lean "$out/frozen/$dir/"
done
cp "$here/runner.rs" "$here/scope.json" "$out/frozen/$here/"
for file in abi.json std.json protocol.json streams/target.json ci/ops.json ci/6.json \
    ecosystem/modules.json ecosystem/protocol.json ecosystem/jobs.json; do
    mkdir -p "$out/frozen/$(dirname "$file")"
    cp "$file" "$out/frozen/$file"
done
daemon="$out/frozen/src/daemon.rs"
mv "$daemon" "$out/daemon.rs"
awk '
    { print }
    /let schedule = p.prepare\(\).ok\(\).map\(Arc::new\);/ {
        print "                witness::captured(&p, &schedule);"
        before++
    }
    /e.ready = schedule;/ { scheduled=1 }
    scheduled && /^                }$/ {
        print "                witness::published();"
        scheduled=0
        after++
    }
    END { if (before!=1 || after!=1) exit 1 }
' "$out/daemon.rs" > "$daemon"
cmp "$out/daemon.rs" src/daemon.rs
printf '\nmod witness { include!(env!("PROMOTION_OBSERVER")); }\npub(crate) use witness::run;\n' >> "$daemon"
printf '\nimpl Session { pub(crate) fn current(&self) -> Arc<Plan> { self.plan.as_ref().unwrap().clone() } }\n' >> "$out/frozen/src/session.rs"
printf '%s\n' 'include!(env!("PROMOTION_LIB"));' 'fn main() { println!("{}", daemon::run()); }' > "$out/probe.rs"
cd "$out/frozen"
build proof Machine Validation Wire Closure Layout Daemon
build proof/induction/lanes Mask Projection Retire LaneBatch Interleave LaneProof
build proof/induction/reuse Pool Assign FirstPass Registers BankProof PackedPlan
build "$here" Resident Occupancy Ownership PromotionProof
export PROMOTION_LIB="$out/frozen/src/lib.rs"
export PROMOTION_OBSERVER="$PWD/$here/runner.rs"
export PROMOTION_CASES="$out/PromotionCases.lean"
cargo rustc --locked --manifest-path "$out/Cargo.toml" --quiet --target-dir "$out/rust" --bin promotion --profile "$profile" -- -Dwarnings
"$out/rust/$mode/promotion" "${2:-}" > "$out/report.json"
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$PROMOTION_CASES" >&2
cat "$out/report.json"
