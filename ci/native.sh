set -eu
case "$1" in
    sources|stores|verify)
        exec sh ci/route.sh "$1"
        ;;
    wtn)
        sh ci/route.sh verify
        cargo build --quiet --locked --manifest-path ../wtn/Cargo.toml --release --bin wtn
        sh ci/arm.sh bin "$WTN"
        ;;
    prior)
        rev=$(jq -er '.program.compare.source|select(test("^[a-f0-9]{40}$"))' perf/protocol.json)
        if ! git --no-replace-objects cat-file -e "$rev^{commit}" 2>/dev/null; then
            git fetch -q --no-tags --no-write-fetch-head --depth=1 https://github.com/kimjooyoon/wtn-zyme.git "$rev"
        fi
        test "$(git --no-replace-objects rev-parse --verify "$rev^{commit}")" = "$rev"
        stage=$(mktemp -d "$PWD/../.zyme-control.XXXXXXXX")
        trap 'rm -r "$stage"' EXIT
        git -C "$(git rev-parse --show-toplevel)" --no-replace-objects archive --format=tar --output="$stage/input.tar" "$rev"
        tar -xf "$stage/input.tar" -C "$stage"
        export CARGO_TARGET_DIR="$PWD/bridge/target"
        cargo build --quiet --release --locked --manifest-path "$stage/bridge/Cargo.toml" --bin wtn-zyme-program
        bin="$CARGO_TARGET_DIR/release/wtn-zyme-prior"
        cp "$CARGO_TARGET_DIR/release/wtn-zyme-program" "$bin"
        printf '%s\n' "$rev" >"$bin.rev"
        sh ci/arm.sh bin "$bin"
        ;;
    adapters)
        sh ci/native.sh prior
        export CARGO_TARGET_DIR="$PWD/bridge/target"
        cargo build --quiet --release --locked --manifest-path bridge/Cargo.toml --bin wtn-zyme-bridge --bin wtn-zyme-view --bin wtn-zyme-program
        cargo build --quiet --release --locked --manifest-path ecosystem/equivalence/Cargo.toml \
            --bin zyme-offers --bin zyme-replay --bin holdings
        for exe in wtn-zyme-bridge wtn-zyme-view wtn-zyme-program zyme-offers zyme-replay holdings; do
            sh ci/arm.sh bin "$CARGO_TARGET_DIR/release/$exe"
        done
        ;;
    pins)
        spec=proof/induction
        old=$(jq -ser 'map(.source.prior)|unique|select(length==1)|.[0]|select(test("^[a-f0-9]{40}$"))' "$spec/targetascii/scope.json" "$spec/targethistory/scope.json")
        rev=$(jq -er '.source.wtn|select(test("^[a-f0-9]{40}$"))' "$spec/targethistory/scope.json")
        if ! git --no-replace-objects cat-file -e "$old^{commit}" 2>/dev/null; then
            git fetch -q --no-tags --no-write-fetch-head --depth=1 https://github.com/kimjooyoon/wtn-zyme.git "$old"
        fi
        test "$(git --no-replace-objects rev-parse --verify "$old^{commit}")" = "$old"
        if ! test -e ../wtn; then
            git init -q ../wtn
            git -C ../wtn fetch -q --no-tags --depth=1 https://github.com/kimjooyoon/wtn.git "$rev"
        fi
        test "$(git -C ../wtn --no-replace-objects rev-parse --verify "$rev^{commit}")" = "$rev"
        stage=$(mktemp -d "${TMPDIR:-/tmp}/zyme-pins.XXXXXXXX")
        trap 'rm -r "$stage"' EXIT
        git -C ../wtn --no-replace-objects archive --format=tar --output="$stage/wtn.tar" "$rev"
        tar -xf "$stage/wtn.tar" -C "$stage"
        host=$(sh ci/arm.sh target)
        for m in "$stage/Cargo.toml" "$spec/rewardrestart/Cargo.toml"; do
            cargo fetch --quiet --locked --target "$host" --manifest-path "$m"
        done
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
