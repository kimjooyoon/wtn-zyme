set -eu
umask 077
export LC_ALL=C TZ=UTC COPYFILE_DISABLE=1
unset ZIP ZIPOPT UNZIP UNZIPOPT CARGO_ENCODED_RUSTFLAGS
z=${ZYME:-target/release/wtn-zyme}
test "$(sh ci/arm.sh target)" = aarch64-apple-darwin
sh ci/arm.sh bin "$z"
export CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_BUILD_JOBS=1
export RUSTFLAGS="-Ctarget-cpu=apple-m1 --remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/src"
"$z" 19 86 cargo build --locked --offline --release --target-dir target/trial-build --example wtn-zyme-trial --example trial-frames >&2
f=target/trial-build/release/examples/wtn-zyme-trial
sh ci/arm.sh bin "$f"
codesign --verify "$f"
if grep -qF "$HOME/" "$f" || grep -qF "$PWD/" "$f"; then exit 1; fi
d=$(mktemp -d "$PWD/target/zyme-bundle.XXXXXXXX")
trap 'rm -r "$d"' EXIT
"$z" 20 audit bundle >"$d/reads" || { cat "$d/reads" >&2; exit 1; }
p=$d/p
mkdir -p "$p/server" "$d/check"
cp "$f" "$p/server/wtn-zyme-trial"
jq -nc '
  {jsonrpc:"2.0",id:0,method:"initialize",params:{protocolVersion:"2025-11-25"}},
  {jsonrpc:"2.0",method:"notifications/initialized"},
  {jsonrpc:"2.0",id:1,method:"tools/list",params:{}}' >"$d/in"
env -i "$f" <"$d/in" >"$d/out"
jq -ces '
  .[0].result.serverInfo as $s | .[1].result.tools as $t |
  select(length==2 and $s.name=="wtn-zyme-trial" and ($t|map(.name))==["zyme_trial"] and
    $t[0].annotations=={readOnlyHint:true,openWorldHint:false,destructiveHint:false}) |
  {manifest_version:"0.3",name:$s.name,version:$s.version,description:"WTN Zyme offline selector replay for Apple Silicon",
   author:{name:"kimjooyoon"},repository:{type:"git",url:"https://github.com/kimjooyoon/wtn-zyme.git"},
   tools:($t|map({name,description})),compatibility:{platforms:["darwin"]},
   server:{type:"binary",entry_point:("server/"+$s.name),mcp_config:{command:("${__dirname}/server/"+$s.name),args:[]}}}' "$d/out" >"$d/config"
"$z" 20 render <"$d/config" >"$p/manifest.json"
(
    cd "$p"
    chmod 644 manifest.json
    chmod 755 server/wtn-zyme-trial
    touch -t 200001010000.00 manifest.json server/wtn-zyme-trial
    zip -X -q -9 ../trial.zip manifest.json server/wtn-zyme-trial
)
printf 'manifest.json\nserver/wtn-zyme-trial\n' >"$d/files"
unzip -Z1 "$d/trial.zip" | cmp - "$d/files"
unzip -qq "$d/trial.zip" -d "$d/check"
cmp "$p/manifest.json" "$d/check/manifest.json"
cmp "$f" "$d/check/server/wtn-zyme-trial"
sh ci/trial.sh "$d/check/server/wtn-zyme-trial" isolated >"$d/checked"
sh ci/trial-grid.sh "$d/check/server/wtn-zyme-trial" >"$d/grid"
target/trial-build/release/examples/trial-frames "$d/check/server/wtn-zyme-trial" >"$d/frames"
jq -ce -f ci/trial-frames.jq "$d/frames" >/dev/null
sha() { shasum -a 256 <"$1" | cut -d' ' -f1; }
digest=$(sha "$d/trial.zip")
out="target/wtn-zyme-trial-darwin-arm64-$digest.mcpb"
if [ -e "$out" ]; then cmp "$d/trial.zip" "$out"; else mv "$d/trial.zip" "$out"; fi
jq -nce --arg path "$out" --arg file "$digest" --arg manifest "$(sha "$p/manifest.json")" --arg bin "$(sha "$f")" --slurpfile check "$d/checked" --slurpfile grid "$d/grid" --slurpfile reads "$d/reads" --slurpfile frames "$d/frames" '
   select(($frames|length)==1) |
   {v:1,scope:"local",file:$path,fileSha256:$file,manifest:$manifest,binary:$bin,trial:$check[0],arguments:$grid[0],frames:$frames[0],inputs:$reads[0],published:false}'
