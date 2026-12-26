set -eu
umask 077
dest=$1
mkdir -p "$dest"
paths=$(mktemp "$dest/.inputs.XXXXXX")
trap 'rm -f "$paths"' EXIT
jq -er 'select(length>0 and .==unique and all(.[];test("^(?:[A-Za-z0-9_][A-Za-z0-9_.-]*/)*[A-Za-z0-9_][A-Za-z0-9_.-]*\\.(rs|lean|json)$")))|.[]' ci/reads.json >"$paths"
while IFS= read -r file; do
    test -f "$file" && test ! -L "$file" || exit 1
    case "$file" in */*) mkdir -p "$dest/${file%/*}" ;; esac
    cp "$file" "$dest/$file"
done <"$paths"
