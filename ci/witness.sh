set -eu
d=$1
rev=$(jq -er '.[0]|select(test("^[a-f0-9]{40}$"))' "$d/run")
base=$(jq -er 'select(.v==1 and .ok==true and .faults==[])|.base|select(test("^[a-f0-9]{40}$"))' "$d/45.json")
sha() { shasum -a 256 <"$1" | cut -d' ' -f1; }
blob() { git --no-replace-objects cat-file blob "$1:$2" >"$d/object"; }
match() {
    if [ "$3" = null ]; then
        test -z "$(git --no-replace-objects ls-tree "$1" -- "$2")"
    else
        blob "$1" "$2"
        test "$(sha "$d/object")" = "$3"
    fi
}
for ref in "$base" "$rev"; do
    test "$(git --no-replace-objects rev-parse --verify "$ref^{commit}")" = "$ref"
done
jq -er --arg base "$base" '
    .edges| select((map(.[0])|unique)==map(.[0]) and length>0) |
    .[] | if length==5 and (.[0]|test("^(?:[a-zA-Z0-9_][a-zA-Z0-9._-]*/)*[a-zA-Z0-9_][a-zA-Z0-9._-]*\\.json$")) and
        .[2]==[[$base,.[0],.[2][0][2]]] and (.[1]|test("^[a-f0-9]{64}$"))
        then [.[0],.[1],(.[2][0][2]|tostring),(.[4]|tostring)]|@tsv else error("edge") end' "$d/45.json" >"$d/edges"
git --no-replace-objects ls-tree -r --name-only "$rev" -- ci/inputs/ >"$d/files"
cut -f1 "$d/edges" | sed 's|^|ci/inputs/|;s|$|.z|' | cmp - "$d/files"
while read -r file program input output; do
    match "$rev" "ci/inputs/$file.z" "$program"
    match "$base" "$file" "$input"
    match "$rev" "$file" "$output"
done <"$d/edges"
blob "$rev" ci/reads.json
jq -cej 'select(.==unique)' "$d/object" >"$d/deps"
jq -e --arg digest "$(sha "$d/deps")" --slurpfile deps "$d/deps" '
    .ok==true and .missing==[] and .extra==[] and .digest==$digest and
    .count==($deps[0]|length) and .source=="ci/reads.json"' "$d/46.json" >/dev/null
if git --no-replace-objects cat-file -e "$rev:ci/trial-reads.json" 2>/dev/null; then
    blob "$rev" ci/trial-reads.json
    jq -cej --slurpfile base "$d/deps" '
        select(.source=="ci/reads.json" and .entry=="examples/wtn-zyme-trial.rs" and
            .exclude==(.exclude|unique) and (.exclude-$base[0])==[] and
            (.exclude|index("src/main.rs"))!=null) |
        ($base[0]-.exclude+[.entry])|sort' "$d/object" >"$d/trial"
    jq -ce --arg digest "$(sha "$d/trial")" --arg rule "$(sha "$d/object")" --slurpfile deps "$d/trial" '
        select(.ok==true and .missing==[] and .extra==[] and .digest==$digest and
            .count==($deps[0]|length) and .source=="ci/reads.json" and
            .projection==["ci/trial-reads.json",$rule,"trial"]) |
        [.count,.digest,.projection]' "$d/54.json" >"$d/isolated"
else
    : >"$d/isolated"
fi
if test -f "$d/50.json"; then
    for row in 0:ci/ops.json 1:ci/held.jq 2:ci/codec.jq; do
        match "$rev" "${row#*:}" "$(jq -er --argjson n "${row%%:*}" '.inputs[$n]' "$d/50.json")"
    done
    jq -er 'select(.v==1 and (.products|map(.[0]))==[0,1,2,4,5,6])|.products[]|@tsv' "$d/50.json" >"$d/actions"
    while read -r i plan result; do
        match "$rev" ".github/workflows/$i.yml" "$result"
        jq -ceS . "$d/object" >"$d/canonical"
        test "$(sha "$d/canonical")" = "$plan"
    done <"$d/actions"
fi
jq -nce --slurpfile source "$d/run" --slurpfile artifact "$d/art" --slurpfile graph "$d/45.json" --slurpfile trial "$d/isolated" \
    --slurpfile reads "$d/46.json" --slurpfile forms "$(if test -f "$d/50.json"; then echo "$d/50.json"; else echo /dev/null; fi)" '
    {v:1,source:$source[0][:3],artifact:$artifact[0],base:$graph[0].base,
      reads:[$reads[0].count,$reads[0].digest],edges:$graph[0].edges,actions:($forms[0].products//[])} +
      (if ($trial|length)==1 then {trial:$trial[0]} else {} end)'
