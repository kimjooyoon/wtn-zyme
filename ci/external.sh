set -eu
umask 077
if [ "$1" = replay ]; then
    test "$#" = 3
    d=$2
    rev=$3
    git --no-replace-objects show "$rev:ci/external.json" >"$d/external-spec"
    git --no-replace-objects show "$rev:proof/ledger/External.smt2" >"$d/external-model"
    (ulimit -f 128; unzip -p "$d/a.zip" external.json >"$d/external")
    jq -cse --slurpfile run "$d/run" --slurpfile art "$d/art" --slurpfile src "$d/62.json" \
        --slurpfile spec "$d/external-spec" --arg model "$(shasum -a 256 <"$d/external-model"|cut -d' ' -f1)" '
        $src[0] as $g | ($g.repo.needs[0]) as $rev |
        select(length==1 and ($run[0][0]==$g.repo["wtn-zyme"][0]) and
            ($g.edges|index(["wtn-zyme#external_listed","reads","needs#diff"]))!=null and
            .[0]==($spec[0]+{source:["needs","diff",$rev],node:1333}) and
            .[0].proof.model==$model and .[0].observed.input_preserved==true and
            .[0].authority==[] and .[0].dispatch==false and .[0].retry==false and .[0].promote==false) |
        {source:$run[0][:3],artifact:$art[0],external:.[0]}' "$d/external"
    exit
fi
test "$#" = 1
d=$1
ref=$(jq -er '[.[]|select(.[:2]==["needs","needs"])|.[2]]|select(length==1)|.[0]|select(test("^[0-9a-f]{40}$"))' ci/source.json)
test "$(git -C "$d/needs" --no-replace-objects rev-parse HEAD)" = "$ref"
src="$d/price-source"
mkdir "$src"
git -C "$d/needs" --no-replace-objects archive -o "$d/needs.tar" "$ref"
tar -xf "$d/needs.tar" -C "$src"
lock=$(git -C "$d/needs" --no-replace-objects rev-parse "$ref:Cargo.lock")
test "$(git hash-object --no-filters "$src/Cargo.lock")" = "$lock"
target=${CARGO_TARGET_DIR:-"$PWD/target"}
CARGO_PROFILE_DEV_OPT_LEVEL=0 cargo build -q --locked --manifest-path "$src/Cargo.toml" --target-dir "$target" --bin needs
test "$(git hash-object --no-filters "$src/Cargo.lock")" = "$lock"
sh ci/arm.sh bin "$target/debug/needs"
sh ci/external-proof.sh >"$d/external-proof"
NEEDS="$target/debug/needs" ZYME="$target/debug/wtn-zyme" sh ci/external-check.sh >"$d/external-check"
jq -cse --arg ref "$ref" --slurpfile expected ci/external.json '
    select(length==2 and .[0].safety=="unsat" and .[0].counterexamples=="sat" and .[0].authority==[] and
            .[0].dispatch==false and .[0].retry==false and .[0].promote==false and (.[1]|type)=="object") |
    {v:1,proof:.[0],observed:.[1],authority:[],dispatch:false,retry:false,promote:false} |
    select($expected==[.]) + {source:["needs","diff",$ref],node:1333}
' "$d/external-proof" "$d/external-check"
