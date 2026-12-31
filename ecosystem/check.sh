set -eu
if [ "${1-}" = --fleet ]; then
    test "$#" = 1
    export ZYME_FLEET_SOURCE="${ZYME_FLEET_SOURCE:-../wtn-mdm/src/fleet.rs}"
    exec cargo test --locked --offline --test ecosystem fleet:: -- --test-threads=1
fi
if [ "$#" != 1 ] || [ "$1" != --oracle ];then
    printf '%s\n' '{"error":"pqc_activation_required","legacy":"wtn-mdm/v1","next":["sh","ecosystem/check.sh","--fleet"],"authority":[],"retry":false}'
    exit 1
fi
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
export CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0
export CARGO_TARGET_DIR="$d/target"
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
serde_json = "1"

[patch."https://github.com/kimjooyoon/lines"]
lines = { path = "../peers/lines" }
TOML
cp ../wtn/Cargo.lock "$d/helper/Cargo.lock"
ln -s "$PWD/ecosystem/oracle.rs" "$d/helper/oracle.rs"
cargo build --quiet --offline --manifest-path "$d/helper/Cargo.toml"
"$d/target/debug/oracle"
