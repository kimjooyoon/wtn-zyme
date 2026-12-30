set -eu
umask 077
case "${GITHUB_ACTIONS-}/${GITHUB_REPOSITORY-}/${GITHUB_EVENT_NAME-}/${GITHUB_REF-}" in
    true/kimjooyoon/wtn-zyme/push/refs/heads/main|true/kimjooyoon/wtn-zyme/push/refs/heads/native/check)
        case "${RUNNER_TEMP-}" in /*) ;; *) exit 1 ;; esac
        stage="$RUNNER_TEMP/zyme-source.measured"
        mkdir "$stage"
        printf '%s\n' "$stage"
        ;;
    *) mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/zyme-source.XXXXXXXX" ;;
esac
