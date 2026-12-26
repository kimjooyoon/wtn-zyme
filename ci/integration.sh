set -eu
host=$(sh ci/arm.sh target)
root=ecosystem/equivalence
cargo fetch --locked --manifest-path ../wtn/Cargo.toml --target "$host"
for dir in order settlement chain projection; do
    cargo fetch --locked --manifest-path "$root/$dir/Cargo.toml" --target "$host"
done
mkdir -p target/combined "$root/target"
for dir in review settlement chain projection; do
    dest="$root/target/$dir"
    if [ ! -e "$dest" ]; then
        ln -s "$PWD/target/combined" "$dest"
    fi
done
