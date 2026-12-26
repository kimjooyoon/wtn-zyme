set -eu
root=target/refs
bins="release oracle wtn wtn-scale wtn-mdm wtn-vpn"
if [ "$1" = key ]; then
    v=$( (uname -sm; sw_vers -productVersion; sysctl -n machdep.cpu.brand_string; rustc -vV; cargo -V; echo "$RUSTFLAGS"; shasum -a 256 ci/peers.json ci/peers.py ci/refs.sh .cargo/config.toml ecosystem/check.sh ecosystem/oracle.rs) | shasum -a 256 | cut -d' ' -f1 )
    echo "key=$v" >>"$GITHUB_OUTPUT"
    exit
fi
mkdir -p "$root"
if [ "$1" = seal ]; then
    (cd "$root"; shasum -a 256 $bins >manifest)
    exit
fi
test "$1" = check
state=miss
if [ -s "$root/manifest" ] && (cd "$root"; shasum -a 256 $bins | cmp -s - manifest); then
    state=hit
    for exe in $bins; do
        if [ ! -x "$root/$exe" ] || [ "$(lipo -archs "$root/$exe")" != arm64 ]; then state=miss; fi
    done
fi
echo "ZYME_REFS=$state" >>"$GITHUB_ENV"
