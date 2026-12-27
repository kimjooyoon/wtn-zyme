set -eu
umask 077
stage=$(mktemp -d "${TMPDIR:-/tmp}/zyme-select.XXXXXXXX")
trap 'rm -r -- "$stage"' EXIT
base=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
head=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
jq -nce --arg base "$base" --arg head "$head" '
  [range(50)|"target\(.)"] as $s |
  def sample($sha;$run;$n):
    [$sha,$run,1] as $src | [$run,"digest","z5-z0-1"] as $art |
    ($s[:$n]) as $done |
    ((50-$n)/5|ceil) as $need |
    ((($n+$need)/2|ceil)*2) as $end |
    {sources:{ok:true,hold:[],repo:{"wtn-zyme":[$sha],wtn:[$base]}},
     checkpoint:{source:$src,artifact:$art,checkpoint:{authority:[],promote:false}},
     plan:{source:$src,artifact:$art,
       gate:{run:$run,attempt:1,ready:true,qualified:true,rejected:{},targets:50,
        verified:$done,done:$n,effects:($done|map({key:.,value:true})|from_entries),
        batch:{action:"check",mode:"bulk",remaining:(50-$n),through:$end,
               minimum:$need,size:($end-$n),prepared:($end-$n),missing:0}},
       plan:{completion:{batch:{remaining_percent_ge:30,minimum_remaining_percent:20,
         round:"ceil",extend:"family",tail:"active_checkpoint",exclude:"verified"}},
        sequence:$s,current:$s,contract:"same",repo:{"wtn-zyme":$sha,wtn:$base},
        backlog:[range(50)|{id:$s[.],family:(./2|floor)}]}}};
  sample($base;1;0),sample($head;2;10),sample($head;2;9),sample($head;2;0)' >"$stage/data"
decision() {
    jq -cs "$1" "$stage/data" | jq -L ci -cse --arg base "$base" --arg head "$head" -f ci/advance.jq
}
decision '.[0],.[1]' | jq -e '.eligible and .resolved==10 and .dispatch==false' >/dev/null
decision '.[0],.[2]' | jq -e '(.eligible|not) and .resolved==9 and .hold==["minimum","pending"]' >/dev/null
decision '.[0],.[3]' | jq -e '(.eligible|not) and .resolved==0 and .missing==10' >/dev/null
decision '.[0],(.[1]|.sources.repo.wtn[0]="v2"|.plan.plan.repo.wtn="v2")' |
    jq -e '.hold==["review_pins"] and .changed==["wtn"]' >/dev/null
decision '.[0],(.[1]|.sources.unresolved=[["wtn/Cargo.lock","revision","needs@other"]])' |
    jq -e '.hold==["new_revision"] and (.unresolved|length)==1' >/dev/null
for edit in '.sources.repo.wtn[0]="x"' '.plan.plan.contract="other"' '.plan.gate.verified[1]="target0"' '.plan.gate.qualified=false' '.plan.gate.done+=1' '.checkpoint.source[1]+=1'; do
    if decision ".[0],(.[1]|$edit)" >"$stage/out"; then exit 1; fi
    test ! -s "$stage/out"
done
