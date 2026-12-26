receipt_key() {
    for source in "$stage/wtn" "$order"; do
        digest "$source/Cargo.toml"
        digest "$source/Cargo.lock"
    done
    rustc -vV
    cargo -V
    printf '%s\n' "$GITHUB_RUN_ID" "$GITHUB_RUN_ATTEMPT" "$GITHUB_JOB" "$GITHUB_SHA"
}

receipt_open() {
    receipt_kind=$1
    case "$receipt_kind" in
        26) receipt_phase=1187; receipt_artifact=60 ;;
        25) receipt_phase=1188; receipt_artifact=61 ;;
        *) exit 2 ;;
    esac
    receipt_key >"$stage/group"
    group=$(digest "$stage/group")
    pool="$PWD/target/receipt-$group"
    reused=false
    if [ "$receipt_kind" = 26 ]; then
        mkdir -m 700 "$pool"
    elif [ -d "$pool" ]; then
        test ! -L "$pool"
        test ! -L "$pool/deps"
        cmp "$stage/group" "$pool/group"
        mv "$pool/deps" "$stage/build"
        reused=true
    fi
    : >"$stage/units"
}

receipt_build() {
    cargo build --quiet --locked --offline --release --target-dir "$target" --manifest-path "$1" --bin "$2" \
        --message-format=json-render-diagnostics >"$stage/messages"
    jq -cse --arg name "$2" --arg output "$target/release/$2" --arg root "$stage/" '
      def local_unit: .package_id|startswith("path+");
      [.[]|select(.reason=="compiler-artifact")] as $units |
      [$units[]|select(local_unit)] as $local |
      [$units[]|select(local_unit|not)] as $deps |
      [$local[]|select(.target.name==$name and .executable==$output and .fresh==false)] as $built |
      select(($built|length)==1 and ($local|all(.manifest_path|startswith($root))) and
        ($deps|all(.package_id|startswith("registry+") or startswith("git+"))) and
        ($name=="received_check" or ($local|all(.fresh==false)))) |
      [$name,($deps|length),([$deps[]|select(.fresh)]|length),($local|length),([$local[]|select(.fresh)]|length)]' \
        "$stage/messages" >>"$stage/units"
}

receipt_close() {
    if [ "$receipt_kind" = 26 ]; then
        cargo clean --frozen --quiet --release --target-dir "$target" --manifest-path "$stage/wtn/Cargo.toml" -p wtn
        cargo clean --frozen --quiet --release --target-dir "$target" --manifest-path "$order/Cargo.toml" \
            -p zyme-order -p wtn-zyme -p deals -p needs -p lines
        for item in wtn received received_check; do test ! -e "$target/release/$item"; done
        cp "$stage/group" "$pool/group"
        mv "$target" "$pool/deps"
    fi
    jq -ces --arg group "$group" --argjson phase "$receipt_phase" --argjson kind "$receipt_kind" --argjson reused "$reused" \
        --arg code "$sha" --arg source "$wt" --arg host "$host" --arg wtn "$WTN_BOUND_SHA256" '
        select(map(.[0])==["wtn","received","received_check"]) |
        {v:1,group:$group,phase:$phase,kind:$kind,restored:$reused,source:[$source,$code],
         binaries:[$wtn,$host],fields:["bin","external","external_fresh","path","path_fresh"],units:.}' \
        "$stage/units" >"$PWD/target/evidence/$receipt_artifact.json"
}
