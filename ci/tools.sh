set -eu
case "$1" in
    z3|lean|both) ;;
    *) exit 2 ;;
esac
case "$(uname -sm)" in
    "Darwin arm64")
        if [ "${GITHUB_ACTIONS-}" = true ] && [ -n "${GITHUB_PATH-}" ]; then
            bin=$(mktemp -d "${RUNNER_TEMP:?}/zyme-jq.XXXXXXXX")
            ln -s /usr/bin/jq "$bin/jq"
            "$bin/jq" -V
            if [ -f ci/bundle-check.jq ]; then
                "$bin/jq" -n -L ci --slurpfile c /dev/null --arg pin '' 'include "bundle-check"; empty | responses | verify($c[0];$pin)'
            fi
            printf '%s\n' "$bin" >>"$GITHUB_PATH"
        fi
        case "$1" in
            z3) brew install z3 ;;
            lean) brew install elan-init ;;
            both) brew install elan-init z3 ;;
        esac ;;
    "Linux aarch64")
        if [ "$1" != lean ] && ! command -v z3 >/dev/null; then
            sudo apt-get -qq update
            sudo apt-get -qq install -y --no-install-recommends z3
        fi
        if [ "$1" != z3 ]; then
            d=$(mktemp -d)
            trap 'rm -r "$d"' EXIT
            file=elan-aarch64-unknown-linux-gnu.tar.gz
            curl -fsSL --retry 3 "https://github.com/leanprover/elan/releases/download/v4.5.0/$file" -o "$d/$file"
            echo "bcbd317af7c5b6a14c55cbaa601045f4bd2513ec36ae38cc0764bd894e270695  $d/$file" | sha256sum -c -
            tar xzf "$d/$file" -C "$d" elan-init
            "$d/elan-init" -y --no-modify-path --default-toolchain none
            echo "$HOME/.elan/bin" >>"$GITHUB_PATH"
        fi ;;
    *) exit 1 ;;
esac
