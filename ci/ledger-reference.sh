set -eu
umask 077
tool=$1
base=$2
target=$3
"$tool" 13 85 0 "$base" "$target" >"$base/offer"
if [ ! -d "$base/verified" ]; then
    cargo build -q --locked --release --manifest-path "$base/wtn/Cargo.toml" --target-dir "$target" --bin wtn --bin wtn-trial
fi
"$tool" 13 85 1 "$base" "$target" >"$base/reference"
