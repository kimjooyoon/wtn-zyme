set -eu
level=${1:-0}
case "$level" in 0|1) ;; *) exit 2 ;; esac
case "${2:-}" in *[!0-9]*) exit 2 ;; esac
test "$#" -le 2 || exit 2
here=proof/induction/serial
out=$(mktemp -d "${TMPDIR:-/tmp}/zyme-serial.XXXXXXXX")
trap 'rm -r "$out"' EXIT
cargo build --quiet --locked --bin wtn-zyme --message-format=json-render-diagnostics > "$out/artifacts"
artifact() {
    jq -ser --arg name "$1" '[.[]|select(.reason=="compiler-artifact" and .target.name==$name)|.filenames[]|select(endswith(".rlib"))]|unique|if length==1 then .[0] else error($name) end' "$out/artifacts"
}
serde_json=$(artifact serde_json)
rmp=$(artifact rmp_serde)
export ZYME=${ZYME:-$(jq -ser '[.[]|select(.target.name=="wtn-zyme" and .executable!=null)|.executable]|unique|if length==1 then .[0] else error("zyme") end' "$out/artifacts")}
test -x "$ZYME"
export SERIAL_BIN="$out/seeded"
compile() {
    rustc --edition 2024 -Dwarnings -Coverflow-checks=yes -L "dependency=$(dirname "$serde_json")" \
        --extern "serde_json=$serde_json" --extern "rmp_serde=$rmp" "$@"
}
cp -R src "$out/"
sources="abi.json protocol.json std.json ci/6.json ci/ops.json ecosystem/modules.json ecosystem/jobs.json ecosystem/protocol.json streams/target.json proof/Machine.lean proof/Validation.lean proof/Wire.lean proof/Closure.lean"
for source in $sources; do
    mkdir -p "$out/$(dirname "$source")"
    cp "$source" "$out/$source"
done
context=src/agent/context.rs
test "$(grep -c '^            serial: 0,$' "$context")" = 1
test ! -L "$out/$context"
sed 's/^            serial: 0,$/            serial: std::env::var("SERIAL_SEED").unwrap().parse().unwrap(),/' "$context" > "$out/$context"
compile --crate-name wtn_zyme --crate-type rlib \
    --extern "hex=$(artifact hex)" --extern "sha2=$(artifact sha2)" \
    --extern "wasm_encoder=$(artifact wasm_encoder)" --extern "wasmparser=$(artifact wasmparser)" \
    --extern "serde=$(artifact serde)" "$out/src/lib.rs" -o "$out/libwtn_zyme.rlib"
CARGO_PKG_VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
export CARGO_PKG_VERSION
compile --extern "wtn_zyme=$out/libwtn_zyme.rlib" --extern "serde=$(artifact serde)" \
    "$out/src/main.rs" -o "$SERIAL_BIN"
sed 's/^            serial: std::env::var("SERIAL_SEED").unwrap().parse().unwrap(),$/            serial: 0,/' "$out/$context" > "$out/initial"
mv "$out/initial" "$out/$context"
diff -qr src "$out/src" >&2
for source in $sources; do
    cmp "$source" "$out/$source"
done
compile "$here/runner.rs" -o "$out/runner"
export SERIAL_CASES="$out/SerialCases.lean"
"$out/runner" "$level" "${2:-}" > "$out/report.json"
jq -e --argjson level "$level" --slurpfile spec "$here/scope.json" 'del(.selected)==$spec[0].rust[$level]' "$out/report.json" > /dev/null
if test "$level" = 0; then
    cat "$out/report.json"
    exit 0
fi
export LEAN_PATH="$out"
toolchain=+leanprover/lean4:v4.34.1
build() {
    dir=$1
    shift
    for unit in "$@"; do
        lean "$toolchain" -DwarningAsError=true -R "$dir" -o "$out/$unit.olean" "$dir/$unit.lean" >&2
    done
}
for unit in SerialHistory SerialWire SerialTrace; do
    awk '/^theorem / {print $2}' "$here/$unit.lean" > "$out/names"
    jq -er --arg unit "$unit" '.kernel.theorems[$unit][]' "$here/scope.json" | cmp - "$out/names"
    cat "$out/names" >> "$out/static"
done
grep -h -o '``[a-zA-Z0-9_]*' "$here/SerialHistory.lean" "$here/SerialAudit.lean" | cut -c3- | cmp - "$out/static"
awk '/^theorem / {print $2}' "$SERIAL_CASES" > "$out/live"
jq -er '.kernel.live.theorems[]' "$here/scope.json" | cmp - "$out/live"
grep -o '``[a-zA-Z0-9_]*' "$SERIAL_CASES" | cut -c3- | cmp - "$out/live"
build proof Machine Validation Wire Closure Encoding Budget
build proof/induction/refine Review Progress Verified Window
build proof/induction/handles HandleStore HandleAge HandleProjection HandleIdentity HandleChecks HandleAudit
build proof/ledger Book Transitions Grouped
build proof/induction/snapshot Slot Quote Spend Bridge SnapshotCheck
build proof/induction/price Native PriceStep PriceLink GroupPrice PriceBatch PriceEvidence
build proof/induction/bytes Octets GroupCodec Segments Output Envelope Exchange Faults
build "$here" SerialHistory SerialWire SerialTrace SerialAudit
lean "$toolchain" -j1 -DwarningAsError=true -R "$out" "$SERIAL_CASES" >&2
count() {
    awk 'END {print NR}' "$1"
}
jq -c --argjson n "$(count "$out/static")" --argjson m "$(count "$out/live")" '.kernel={theorems:$n,live:$m}' "$out/report.json"
