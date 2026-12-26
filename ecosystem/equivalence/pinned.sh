digest(){
    openssl dgst -sha256 -r "$1" | awk '{print $1}'
}
origin(){
    git --no-optional-locks --no-replace-objects -C "$1" rev-parse "$2^{tree}"
}
snapshot(){
    repo=$1
    id=$2
    name=$3
    mkdir "$stage/$name"
    git --no-optional-locks --no-replace-objects -C "$repo" archive --format=tar --output="$stage/source.tar" "$id"
    tar -xf "$stage/source.tar" -C "$stage/$name"
}
paired_receipts(){
    lock=$1
    shift
    case "$*" in
        "25 1"|"26") ;;
        *) exit 1 ;;
    esac
    snapshot . "$sha" zyme
    snapshot ../wtn "$wt" wtn
    [ "$(digest "$stage/wtn/Cargo.lock")" = "$lock" ]
    order="$stage/zyme/ecosystem/equivalence/order"
    peers="$stage/zyme/ci/peers.json"
    for peer in lines deals needs; do
        pin=$(jq -er --arg key "$peer" '.[]|select(.[0]==$key)|.[2]|select(test("^[a-f0-9]{40}$"))' "$peers")
        [ "$pin" = "$(jq -er --arg key "$peer" '.[$key][0]' "$order/../settlement/sources.json")" ]
        snapshot "../$peer" "$pin" "$peer"
    done
    grouped=false
    if [ "${ZYME_RECEIPT:-}" = 1 ] && [ "${GITHUB_ACTIONS:-}" = true ] && [ -z "${CARGO_TARGET_DIR:-}" ]; then
        . "$PWD/ci/receipt.sh"
        grouped=true
        receipt_open "$1"
        target="$stage/build"
    else
        target=${CARGO_TARGET_DIR:-"$stage/build"}
        mkdir -p "$target"
        target=$(cd "$target" && pwd -P)
    fi
    build(){
        if [ "$grouped" = true ]; then
            receipt_build "$1" "$2"
        else
            cargo build --quiet --locked --offline --release --target-dir "$target" --manifest-path "$1" --bin "$2"
        fi
    }
    build "$stage/wtn/Cargo.toml" wtn
    build "$order/Cargo.toml" received
    if [ "$1" = 26 ]; then
        cmp "$src/order/received.approved.json" "$order/received.approved.json"
    else
        cp "$src/order/received.approved.json" "$order/"
    fi
    cp "$src/order/received.approved.cases.json" "$order/"
    for file in received_check.rs received/anchor.rs received/approved_check.rs received/follow_check.rs received/route_check.rs received/current_check.rs; do
        cp "$src/order/src/bin/$file" "$order/src/bin/$file"
    done
    build "$order/Cargo.toml" received_check
    bin="$target/release"
    unset WTN_CANDIDATE WTN_CANDIDATE_SHA256 WTN_BOUND_NAMES
    WTN="$bin/wtn"
    WTN_BOUND="$WTN"
    WTN_BOUND_SHA256=$(digest "$WTN")
    export WTN WTN_BOUND WTN_BOUND_SHA256
    host=$(digest "$bin/received")
    tester=$(digest "$bin/received_check")
    mkdir "$stage/local"
    TMPDIR="$stage/local" "$bin/received_check" "$@" > "$stage/sample"
    [ "$(digest "$bin/received_check")" = "$tester" ]
    [ "$(digest "$bin/received")" = "$host" ]
    [ "$(digest "$WTN")" = "$WTN_BOUND_SHA256" ]
    if [ "$grouped" = true ]; then receipt_close; fi
}
