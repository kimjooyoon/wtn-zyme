set -eu
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
export CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0
export CARGO_TARGET_DIR="$d/target"
if [ -z "${ZYME:-}" ] && [ ! -x target/release/wtn-zyme ]; then
    cargo build --offline --locked --release --quiet --bin wtn-zyme
    export ZYME="$CARGO_TARGET_DIR/release/wtn-zyme"
fi
if [ "${ZYME_REFS:-}" = hit ]; then
    mkdir -p "$d/target/debug"
    cp target/refs/oracle "$d/target/debug/oracle"
    for name in wtn wtn-scale wtn-mdm wtn-vpn; do cp "target/refs/$name" "$d/$name"; done
    PYTHONOPTIMIZE=0 python3 -B ecosystem/check.py "$d"
    exit
fi
mkdir "$d/helper"
ln -s "$PWD/.." "$d/peers"
cat >"$d/helper/Cargo.toml" <<'TOML'
[package]
name = "oracle"
version = "0.0.0"
edition = "2024"
publish = false

[[bin]]
name = "oracle"
path = "oracle.rs"

[workspace]

[dependencies]
deals = { path = "../peers/deals" }
lines = { path = "../peers/lines" }
needs = { path = "../peers/needs" }
ed25519-dalek = "3"
serde_json = "1"

[patch."https://github.com/kimjooyoon/lines"]
lines = { path = "../peers/lines" }
TOML
cp ../wtn/Cargo.lock "$d/helper/Cargo.lock"
ln -s "$PWD/ecosystem/oracle.rs" "$d/helper/oracle.rs"
cargo build --quiet --offline --manifest-path "$d/helper/Cargo.toml"
peer_binary() {
    name=$1
    package=$2
    binary=$3
    shift 3
    built="../$name/target/debug/$binary"
    if [ -x "$built" ] && [ -z "$(find "../$name/Cargo.lock" "../$name/Cargo.toml" "$@" -type f -newer "$built" -print -quit)" ]; then
        ln -s "$PWD/$built" "$d/$name"
    else
        cargo build --quiet --offline --locked --manifest-path "../$name/Cargo.toml" --package "$package" --bin "$binary"
        cp "$CARGO_TARGET_DIR/debug/$binary" "$d/$name"
    fi
}
peer_binary wtn wtn wtn ../wtn/src
peer_binary wtn-scale wtn wtn ../wtn-scale/src
peer_binary wtn-mdm wtn-mdm wtn-mdm ../wtn-mdm/src
peer_binary wtn-vpn access-market access-market ../wtn-vpn/market ../wtn-vpn/contract ../wtn-vpn/issuer
PYTHONOPTIMIZE=0 python3 -B ecosystem/check.py "$d"
if [ "${ZYME_REFS:-}" = miss ]; then
    cp "$d/target/debug/oracle" target/refs/oracle
    for name in wtn wtn-scale wtn-mdm wtn-vpn; do cp -L "$d/$name" "target/refs/$name"; done
    sh ci/refs.sh seal
fi
