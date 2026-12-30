set -eu
umask 077
test "$#" = 1 || test "$#" = 2
exec "${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 13 156 "$1" "${2:-ci/vectors.jsonl}"
