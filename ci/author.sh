set -eu
z=$1
dest=$2
base=$("$z" 20 base | jq -er 'select(test("^[0-9a-f]{40}$"))')
if ! git --no-replace-objects cat-file -e "$base^{commit}" 2>/dev/null; then
    git fetch --quiet --no-tags --no-write-fetch-head --depth=1 https://github.com/kimjooyoon/wtn-zyme.git "$base"
fi
test "$(git --no-replace-objects rev-parse --verify "$base^{commit}")" = "$base"
"$z" 20 check >"$dest" || { cat "$dest"; exit 1; }
jq -ce --arg base "$base" 'select(.ok and .base==$base and .faults==[])|[.base,(.edges|length),[.edges[][3]]]' "$dest"
"$z" 20 audit >"$(dirname "$dest")/46.json" || { cat "$(dirname "$dest")/46.json"; exit 1; }
cat "$(dirname "$dest")/46.json"
ZYME="$z" sh ci/actions.sh check >"$(dirname "$dest")/50.json"
"$z" 20 scan >"$(dirname "$dest")/51.json"
