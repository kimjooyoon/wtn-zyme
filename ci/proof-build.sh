set -eu
umask 077
dir=$1
pool=$2
name=$3
case "$name" in
    choice) phase=1217 ;;
    approval) phase=1218 ;;
    *) exit 2 ;;
esac
cmp Cargo.lock "$dir/Cargo.lock"
messages=$dir/cargo.jsonl
cargo rustc --locked --offline --quiet --manifest-path "$dir/Cargo.toml" --target-dir "$pool" \
    --message-format=json-render-diagnostics --bin "zyme-$name" -- -Dwarnings >"$messages"
if [ "${ZYME_PROOF_POOL:-0}" = 1 ]; then
    test "$pool" = "$PWD/bridge/target"
    test ! -L "$pool"
    jq -cse --arg root "$dir" --arg bin "zyme-$name" --arg pool "$pool" --argjson phase "$phase" '
        [.[]|select(.reason=="compiler-artifact")] as $all |
        [$all[]|select(.package_id|startswith("path+"))] as $local |
        [$all[]|select(.package_id|startswith("registry+"))] as $deps |
        select(.[-1].success==true and ($local|length)==1 and
          ($deps|length)>0 and ($all|length)==1+($deps|length) and
          ($local[0]|.manifest_path==$root+"/Cargo.toml" and .fresh==false and
            .target.name==$bin and .executable==$pool+"/debug/"+$bin)) |
        {v:1,phase:$phase,bin:$bin,rebuilt:true,external:($deps|length),
          reused:([$deps[]|select(.fresh)]|length),
          units:([$deps[]|[.package_id,.target.name,.features,.fresh]]|sort)}' \
        "$messages" >"target/evidence/$name-units.json"
    jq -ce 'del(.units)' "target/evidence/$name-units.json" >&2
fi
