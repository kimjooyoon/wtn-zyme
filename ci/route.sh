set -eu
choose() {
    printf 'host=%s\nreason=%s\n' "$1" "$2" >>"$GITHUB_OUTPUT"
    printf '### %s · %s\n' "$1" "$2" >>"$GITHUB_STEP_SUMMARY"
    exit 0
}
case "${ZYME_HOST:-auto}" in
    macos-15|ubuntu-24.04-arm) choose "$ZYME_HOST" explicit ;;
    ''|auto) ;;
    *) exit 2 ;;
esac
base="repos/$GITHUB_REPOSITORY/actions"
if [ "${GITHUB_REF:-}" = refs/heads/native/check ]; then
    prior=$(gh api "$base/runs?branch=native%2Fcheck&event=push&status=success&per_page=10" --jq '[.workflow_runs[] | select(.path==".github/workflows/2.yml" and .conclusion=="success")][0].head_sha // ""') || prior=''
    if printf '%s\n' "$prior" | jq -Res 'rtrimstr("\n")|test("^[0-9a-f]{40}$")' >/dev/null; then
        printf 'verified=%s\n' "$prior" >>"$GITHUB_OUTPUT"
    fi
fi
if [ "${GITHUB_REF:-}" = refs/heads/native/arm64 ] || [ "${GITHUB_REF:-}" = refs/heads/native/check ]; then
    runs=$(gh api "$base/runs?branch=native%2Farm64&event=push&per_page=10" --jq '.workflow_runs|map(select(.path==".github/workflows/1.yml")|{id,created_at,conclusion})') || choose ubuntu-24.04-arm history_unavailable
else
    runs=$(gh api "$base/workflows/0.yml/runs?branch=main&event=push&per_page=10" --jq '.workflow_runs|map({id,created_at,conclusion})') || choose ubuntu-24.04-arm history_unavailable
fi
ids=$(printf '%s' "$runs" | jq -er --arg id "$GITHUB_RUN_ID" '
    [ .[] | select((.id|tostring)!=$id and (now-(.created_at|fromdateiso8601))<3600) | .id ][:6] | join(" ")') || choose ubuntu-24.04-arm history_invalid
for id in $ids; do
    case "$id" in ''|*[!0-9]*) exit 2 ;; esac
    jobs=$(gh api "$base/runs/$id/jobs?per_page=30") || choose ubuntu-24.04-arm jobs_unavailable
    verdict=$(printf '%s' "$jobs" | jq -er -f ci/route.jq) || choose ubuntu-24.04-arm jobs_invalid
    case "$verdict" in
        capacity|queue) choose ubuntu-24.04-arm "$verdict.$id" ;;
        acquired) choose macos-15 "acquired.$id" ;;
        empty) ;;
        *) exit 2 ;;
    esac
done
choose macos-15 preferred
