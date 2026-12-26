base=$(jq -er '.source.prior|select(test("^[0-9a-f]{40}$"))' "$here/scope.json")
mkdir "$out/prior"
git --no-optional-locks --no-replace-objects archive --format=tar --output="$out/prior.tar" "$base"
tar -xf "$out/prior.tar" -C "$out/prior"
build_bin() {
    cargo build --quiet --locked --offline --manifest-path "$1" --bin wtn-zyme --target-dir "$2" \
        --message-format=json-render-diagnostics > "$out/exe"
    jq -ser '[.[] | select(.reason=="compiler-artifact" and .target.name=="wtn-zyme") | .executable | strings] | unique | select(length==1) | .[0]' "$out/exe"
}
Z_PRIOR=$(build_bin "$out/prior/Cargo.toml" "${CARGO_TARGET_DIR:-target}/proof-legacy-$base")
Z_CURRENT=$(build_bin Cargo.toml "${CARGO_TARGET_DIR:-target}")
test -x "$Z_PRIOR"
test -x "$Z_CURRENT"
export Z_PRIOR Z_CURRENT
cargo build --quiet --offline --locked --manifest-path "$here/../rewardrestart/Cargo.toml" --bin "$binary" --target-dir "${CARGO_TARGET_DIR:-target}" --message-format=json-render-diagnostics > "$out/build"
runner=$(jq -ser --arg binary "$binary" '[.[] | select(.reason=="compiler-artifact" and .target.name==$binary) | .executable | strings] | unique | select(length==1) | .[0]' "$out/build")
test -x "$runner"
