set -eu
umask 077
exec "${ZYME_SOURCE:-target/debug/wtn-zyme-source}" 13 64
