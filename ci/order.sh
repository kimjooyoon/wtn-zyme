set -eu
umask 077
case "$1" in review|overlay) ;; *) exit 2 ;; esac
test "$#" = 2 && test -d "$2/src/bin" && test ! -L "$2/src/bin"
root=ecosystem/equivalence/order/src/bin
list=$(mktemp "$2/.inputs.XXXXXXXX")
trap 'rm -f "$list"' EXIT
jq -er --arg kind "$1" '.[$kind] | select(type=="array" and length>0 and .==unique and
  all(.[];test("^(received|received_check)(/[a-z0-9_]+)*[.]rs$"))) | .[]' ci/order.json >"$list"
while IFS= read -r file; do
    test -f "$root/$file" && test ! -L "$root/$file"
    dest="$2/src/bin/$file"
    test ! -L "$dest"
    mkdir -p "$(dirname "$dest")"
    cp "$root/$file" "$dest"
done <"$list"
