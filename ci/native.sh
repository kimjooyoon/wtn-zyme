set -eu
case "$1" in
    sources)
        ids=''
        for name in wtn needs deals lines; do
            rev=$(jq -er --arg name "$name" '[.[] |select(.[0]==$name and .[1]==$name) | .[2]]|select(length==1)|.[0]|select(test("^[a-f0-9]{40}$"))' ci/peers.json)
            (
                mkdir "../$name"
                cd "../$name"
                git init -q
                git fetch -q --no-tags --depth=1 "https://github.com/kimjooyoon/$name.git" "$rev"
                git checkout --detach -q FETCH_HEAD
                test "$(git rev-parse HEAD)" = "$rev"
            ) &
            ids="$ids $!"
        done
        status=0
        for id in $ids; do wait "$id" || status=1; done
        exit "$status"
        ;;
    deps)
        host=$(sh ci/arm.sh target)
        for m in ../wtn/Cargo.toml ecosystem/equivalence/order/Cargo.toml; do
            cargo fetch --locked --target "$host" --manifest-path "$m"
        done
        ;;
    received)
        unset WTN
        sh ecosystem/equivalence/received.sh
        ;;
    ledger)
        pin=$(jq -er '.[]|select(.[0]=="wtn")|.[2]' ci/peers.json)
        ref="ecosystem/equivalence/target/received-origin-$pin/release/wtn"
        test -x "$ref"
        sh tests/wtn.sh "$ref"
        sh tests/write.sh "$ref"
        ;;
    *) exit 2 ;;
esac
