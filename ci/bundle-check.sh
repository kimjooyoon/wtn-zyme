set -eu
test "$#" = 0
exec "${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 13 71 0
