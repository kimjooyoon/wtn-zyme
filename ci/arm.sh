set -eu
export LC_ALL=C
case "$(uname -sm)" in
    "Darwin arm64")
        host=aarch64-apple-darwin
        test "$(sysctl -n hw.optional.neon)" = 1
        ;;
    "Linux aarch64")
        host=aarch64-unknown-linux-gnu
        grep -Eq '^Features[[:space:]]*:.*[[:space:]]asimd([[:space:]]|$)' /proc/cpuinfo
        ;;
    *) exit 1 ;;
esac
case "${1:-report}" in
    bin)
        test -x "$2"
        case "$host" in
            aarch64-apple-darwin) test "$(lipo -archs "$2")" = arm64 ;;
            *) readelf -h "$2" | awk '/Class:/ { c=$2 } /Machine:/ { m=$2 } /Data:/ { le=/little endian/ } END {exit !(c=="ELF64"&&m=="AArch64"&&le)}' ;;
        esac
        exit ;;
    native|target|identity|report) ;;
    *) exit 2 ;;
esac
test "$(rustc -vV | awk '/^host:/ { print $2 }')" = "$host"
case "${1:-report}" in
    native) exit ;;
    target) echo "$host"; exit ;;
esac
case "$host" in
    aarch64-apple-darwin)
        chip=$(sysctl -n machdep.cpu.brand_string)
        os=$(sw_vers -productVersion)
        line=$(sysctl -n hw.cachelinesize)
        page=$(sysctl -n hw.pagesize)
        ;;
    *)
        chip=$(lscpu | awk -F ': +' '/^Model name:/ {print $2;exit}')
        if [ -z "$chip" ]; then chip=$(awk '/^CPU (implementer|part|revision)/ {printf "%s ",$NF} /^$/ {exit}' /proc/cpuinfo); fi
        os=$(uname -r)
        line=$(getconf LEVEL1_DCACHE_LINESIZE 2>/dev/null || echo 0)
        case "$line" in ''|0|*[!0-9]*) line=$(cat /sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size) ;; esac
        page=$(getconf PAGESIZE)
        ;;
esac
if [ "${1:-report}" = report ]; then sh ci/arm.sh bin "$ZYME"; fi
test -n "$chip" && test "$line" -gt 0 && test "$page" -gt 0 || exit 1
jq -cn --arg host "$host" --arg chip "$chip" --arg os "$os" --arg rust "$(rustc --version)" --argjson line "$line" --argjson page "$page" '[1,$host,$chip,$os,$rust,$line,$page]'
