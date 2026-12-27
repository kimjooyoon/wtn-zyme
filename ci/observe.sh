set -eu
mkdir -p target/evidence
log=$(mktemp "${TMPDIR:-/tmp}/zyme.XXXXXXXX")
trap 'rm -f "$log"' EXIT
code=0
case "$(uname -s)" in
    Darwin) scale=1; opts=-lp ;;
    Linux)
        if [ ! -x /usr/bin/time ]; then
            sudo apt-get -qq update
            sudo apt-get -qq install -y --no-install-recommends time
        fi
        scale=1024
        opts=-q ;;
    *) exit 1 ;;
esac
key=$1
tag=$2
shift 2
if [ "$#" = 0 ]; then
    dest=target/evidence/22.jsonl
    set -- /bin/bash --noprofile --norc -eo pipefail -c "$ZYME_PHASE"
else
    test "$#" -ge 2
    dest=$1
    shift
fi
if [ "$scale" = 1024 ]; then
    set -- -f 'real %e\n%M maximum resident' "$@"
fi
LC_NUMERIC=C /usr/bin/time "$opts" -o "$log" "$@" || code=$?
LC_ALL=C awk -v scale="$scale" -v k="$key" -v tag="$tag" -v code="$code" '
$1=="real" { t=$2 }
$2=="maximum" && $3=="resident" { r=$1 }
END {
 if(t==""||r=="") exit 1
 printf "[%d,\"%s\",%d,%.0f,%.0f]\n",k,tag,code,t*1000,r*scale
}' "$log" >>"$dest"
exit "$code"
