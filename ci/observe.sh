set -eu
mkdir -p target/evidence
log=$(mktemp "${TMPDIR:-/tmp}/zyme.XXXXXXXX")
trap 'rm -f "$log"' EXIT
code=0
/usr/bin/time -lp -o "$log" /bin/bash --noprofile --norc -eo pipefail -c "$ZYME_PHASE" || code=$?
LC_ALL=C awk -v k="$1" -v tag="$2" -v code="$code" '
$1=="real" { t=$2 }
$2=="maximum" && $3=="resident" { r=$1 }
END {
 if(t==""||r=="") exit 1
 printf "[%d,\"%s\",%d,%.0f,%.0f]\n",k,tag,code,t*1000,r
}' "$log" >>target/evidence/22.jsonl
exit "$code"
