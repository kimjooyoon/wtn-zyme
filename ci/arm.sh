set -eu
test "$(uname -sm)" = "Darwin arm64"
test "$(lipo -archs "$ZYME")" = arm64
test "$(rustc -vV | awk '/^host:/ { print $2 }')" = aarch64-apple-darwin
test "$(sysctl -n hw.optional.neon)" = 1
jq -cn --arg chip "$(sysctl -n machdep.cpu.brand_string)" --arg os "$(sw_vers -productVersion)" --arg rust "$(rustc --version)" --argjson line "$(sysctl -n hw.cachelinesize)" --argjson page "$(sysctl -n hw.pagesize)" '[1,"aarch64-apple-darwin",$chip,$os,$rust,$line,$page]'
