set -eu
jq -er --arg script "$1/check.sh" --slurpfile inputs ci/reads.json '
  .[$script][0] as $p | select($p|type=="string") |
  select(($inputs[0]|index($p))!=null and ($p|test("^src/([a-z0-9_]+/)*[a-z0-9_]+\\.rs$"))) | $p' ci/hooks.json
