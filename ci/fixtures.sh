set -eu
umask 077
test "$#" = 2
stage=$(mktemp -d "${TMPDIR:-/tmp}/zyme-cases.XXXXXXXX")
trap 'rm -r -- "$stage"' EXIT
trap 'exit 1' HUP INT TERM
case "$1" in
    run|emit)
        dir=$2
        pin=$(jq -er '.graph' "$dir/gate.json")
        "${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 11 "$dir/62.json" "$pin" >"$stage/result"
        if [ "$1" = emit ]; then
            jq -ce '.suite' "$stage/result" | "${ZYME:-target/debug/wtn-zyme}" 20 emit ci/fixtures.json >&2
        fi
        suite=ci/fixtures.json ;;
    replay)
        dir=$2
        rev=$(jq -er '.[0]' "$dir/run")
        git --no-replace-objects show "$rev:ci/fixtures.json" >"$stage/spec"
        suite="$stage/spec"
        (ulimit -f 128; unzip -p "$dir/a.zip" fixtures.json >"$stage/result") ;;
    *) exit 2 ;;
esac
jq -cse --slurpfile s "$suite" --slurpfile g "$dir/gate.json" '
   select(length==1 and ($s|length)==1)|.[0] |
   select((keys==["overlap","suite"]) and .suite==$s[0] and
      .suite.promote==false and .suite.dispatch==false and .suite.retry==false and
      .suite.authority==[] and .suite.kind=="synthetic" and .suite.references=="required" and
      .suite.ids>=($g[0].targets/5|ceil) and
      .suite.ids==(.suite.by_rank|length) and .suite.cases==([.suite.by_rank[][1]]|add) and
      .suite.ids==([.suite.by_rank[][0]]|unique|length) and
      (.suite.digest|test("^[0-9a-f]{64}$")) and
      .overlap=={parallel_readers:256,before:256,pinned:256,racing:256,after_ack:256,torn_snapshot:0})' "$stage/result"
