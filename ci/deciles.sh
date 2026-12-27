set -eu
test "$#" = 1
exec "${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 13 63 "$1"
