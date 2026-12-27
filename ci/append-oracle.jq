def require($test;$label): if $test then . else error("append-oracle: "+$label) end;
def orders: [range(112)|{id:("r"+tostring),reward:(2+(.%29))}];
def delivered($s): ($s|map(.id))+["copy"];
def reads($s): delivered($s)+["bin","escaped"];
def absent: ["staged","other","bad"];
def snapshots($s):
    (orders[]|"claim "+.id),
    (delivered($s)[]|"claim "+.),
    (reads($s)[]|"read "+.),
    (absent[]|"claim "+.);
def request($id;$name;$args):
    {jsonrpc:"2.0",id:$id,method:"tools/call",params:{name:$name,arguments:$args,
        _meta:{"io.modelcontextprotocol/protocolVersion":"2026-07-28",
               "io.modelcontextprotocol/clientCapabilities":{}}}};
def requests($s;$pin):
    request(1;"ledger_head";{}),
    request(2;"receipts";{revision:$pin,ids:(delivered($s)+(orders|map(.id))+absent)}),
    request(3;"claims";{revision:$pin,ids:delivered($s),original:true,include_text:true}),
    request(4;"reads";{revision:$pin,ids:reads($s),original:true});

def records:
    require(endswith("\n");"incomplete line") | split("\n")[:-1];
def frames: records|map(fromjson);
def one: frames|require(length==1;"extra reply")|.[0];
def byte_count: length/2;
def flip($at):
    .[:2*$at]+(if .[2*$at:2*$at+2]=="00" then "01" else "00" end)+.[2*$at+2:];
def source_layout:
    records | reduce .[] as $line ({at:0,spans:[]};
        (.at+($line|utf8bytelength)+1) as $end |
        .spans+=[[.at,$end]] | .at=$end) | .spans;
def sizes: map(.[1]-.[0]);
def rejected(f): [try (f|true) catch false]==[false];
def acknowledgment($n):
    if .=="" then null
    elif (try (one=={added:$n}) catch false) then "committed"
    elif (try ((one|.error=="refused" and (.because|type)=="string" and (has("added")|not))) catch false)
    then "refused" else null end;

def ledger_check:
    require(.empty=="" and .seed==.old and .old+.batch==.log and
        .raw==.old_text+.input and (.log|byte_count)==(.raw|utf8bytelength);"file identity") |
    require(.duplicate==.log and .conflict==.log and .suffix==.log;"refused image") |
    require((.old|length)>0 and (.batch|length)>0 and (.log|byte_count)<=4096;"span limits") |
    require((.samples|map(.id))==["bin","text","mixed","escaped"] and
        (.samples|map(.hex))==["ff","6666","0d0a00ff","00225c0aeab080"];"body bytes") |
    require((.input|records)==[orders[]|"offer \(.id) p \(.reward)"];"input fixture") |
    require((.init|one)=={added:11} and (.added|one)=={added:(orders|length)};"add acknowledgment") |
    require(([.again,.failed,.malformed]|map(one.statement))==[null,3,2] and
        ([.again,.failed]|all(one.because|contains("claim r0 already"))) and
        ([.again,.failed,.malformed]|all(acknowledgment(0)=="refused"));"refusal position");

def snapshot_check($s):
    (orders|length) as $n | delivered($s) as $ids |
    require(length==([snapshots($s)]|length);"snapshot count") |
    require((.[:$n]|map({id:.claim,reward:.reward}))==orders and
        all(.[:$n][];.phase=="offered" and .payer=="p");"offered identity") |
    require((.[$n:$n+5]|map(.claim))==$ids and
        all(.[$n:$n+5][];.phase=="paid" and .payer=="p" and .by=="maker");"claim identity") |
    ($s|map(if (.value|type)=="string" then .value else .hex end)) as $display |
    require(.[$n+5:$n+12]==$display+[$display[0],$display[0],$display[3]];"display bytes") |
    require(.[-3:]==[absent[]|{error:"no_claim",name:.}];"failed orders");

def receipt_check($s;$pin):
    require(map(.id)==[1,2,3,4] and all(.[];.jsonrpc=="2.0" and .error==null and
        .result.resultType=="complete" and .result.isError!=true and
        .result.structuredContent.revision==$pin and
        (.result.content[0].text|fromjson)==.result.structuredContent);"RPC identity") |
    map(.result.structuredContent) as [$head,$book,$claims,$read] |
    ($s|map(.value)) as $raw |
    require($read.items==$raw+[0,0,3] and ($claims.items|map(.text))==$raw+[0] and
        ($claims.items|map(.claim))==delivered($s);"original body reference") |
    require($book.columns==["gross","fee","net","free","earned","day"] and
        $book.positions==[0,1,2,3,4]+[orders[]|"offered"]+[null,null,null] and
        ($book.rows|length)==5 and ($book.rows|map(.[0]))==[10,11,12,13,17];"receipt order") |
    require(all(range(5);. as $i|$claims.items[$i] as $c|
        $c.phase=="paid" and $c.by=="maker" and $c.payer=="p" and
        [$book.columns[] as $field|$c.paid[$field]]==$book.rows[$book.positions[$i]]);"receipt binding") |
    {aliases:[$read.items|to_entries[]|if (.value|type)=="number" then .value else .key end],
     receipts:($book.rows|length)};

def corrupt_wire($i;mutate):
    .[$i].result |= (.structuredContent|=mutate | .content[0].text=(.structuredContent|tojson));

def observed:
    ledger_check |
    .samples as $s | .pin as $pin |
    (.snapshot|frames|snapshot_check($s)) as $snap |
    (.response|frames) as $rpc | ($rpc|receipt_check($s;$pin)) as $seen |
    (.old_text|source_layout) as $base | (.input|source_layout) as $spans |
    (.raw|records|map(select(startswith("prove "))|split(" "))) as $proved |
    require(($proved|map(.[1]))==($s|map(.id)) and ($proved|map(.[3]))==($s|map(.hex));"proof material") |
    [(.old|=flip(0)),(.batch|=flip(2)),(.log|=flip(5)),(.conflict|=flip(1)),
        (.duplicate+=.batch),(.suffix=.suffix[:-2]),(.samples[0].hex="6666"),
        (.added=(.added|one|.added+=1|tojson)+"\n"),(.added=""),(.added=.added[:-2])] as $fixtures |
    require(all($fixtures[];rejected(ledger_check));"fixture corruption accepted") |
    [$snap|(.[:10]),(.[0].claim="r1"),(.[114].by="other"),(.[117]="altered")] as $bad_reads |
    require(all($bad_reads[];rejected(snapshot_check($s)));"snapshot corruption accepted") |
    [$rpc|(.[:3]),(del(.[1])),(corrupt_wire(1;.rows[0][0]+=1)),
        (corrupt_wire(1;.positions[0]=1)),(corrupt_wire(1;.revision="wrong")),
        (corrupt_wire(2;.items[0].claim="text")),(corrupt_wire(3;.items[0]="ff")),
        (corrupt_wire(3;.items[4]=1))] as $bad_rpc |
    require(all($bad_rpc[];rejected(receipt_check($s;$pin))) and
        (.response[:-2]|rejected(frames|receipt_check($s;$pin)));"receipt corruption accepted") |
    .+{seen:$seen,base:$base,spans:$spans,old_size:(.old|byte_count),size:(.batch|byte_count),
       snapshots:($snap|length),payload:($s|map(.hex)|join("")),replayed:($proved|map(.[3])|join("")),
       controls:{fixture:($fixtures|length),snapshot:($bad_reads|length),rpc:(($bad_rpc|length)+1)}};

def probe($tag;$at;$op;$args;$want):
    {tag:$tag,at:$at,op:("span_"+$op),args:$args,want:$want};

def boundaries:
    . as $w | .old_size as $b | (.spans|sizes) as $lengths |
    probe("cut";0;"torn";[.old,.batch,$lengths,.log[:2*$b]];["torn",$b,0,$b]),
    (.spans|to_entries[]|.key as $i|.value as [$lo,$hi]|
        (($lo+6),($hi-1),$hi) as $cut |
        (if $cut==$hi then $hi else $lo end) as $kept |
        probe("cut";$cut;"torn";[$w.old,$w.batch,$lengths,$w.log[:2*($b+$cut)]];
            if $cut==$w.size then ["complete",$b+$cut,0,null]
            else ["torn",$b+$kept,$cut-$kept,$b+$cut] end)),
    (.spans|to_entries[]|.key as $i|.value as [$lo,$hi]|
        probe("budget";$hi-1;"budget";[$lengths,[$b,0,0],$b+$hi-1];
            [$i,(if $i==0 then 0 else $b+$lo end),$w.size-$lo]),
        probe("budget";$hi;"budget";[$lengths,[$b,0,0],$b+$hi];[$i+1,$b+$hi,$w.size-$hi]),
        probe("mutated_id";$lo+7;"diff";[$w.batch,$lengths,($w.log[2*$b:]|flip($lo+7))];
            ["changed",$lo+7,$i]));

def identities:
    .old_size as $b | (.spans|sizes) as $lengths |
    (.spans|map(.+[$b+.[0],$b+.[1]])) as $mapping |
    (reduce .samples[] as $s ([]; (.[-1][1]//0) as $p|.+[[$p,$p+($s.hex|byte_count)]])) as $bodies |
    ($bodies|map(.+.)) as $rawmap |
    ([$bodies|to_entries[]|[.key+1]+.value]+[[5]+$bodies[0]]) as $grants |
    probe("layout";0;"split";[.batch,$lengths];.spans),
    probe("layout";1;"stop";[.size,(.spans|map(.+[.[1]]))];["complete",(.spans|length)]),
    probe("layout";2;"map";[.batch,.log,$mapping];["equal",$mapping]),
    probe("layout";3;"map";[.payload,.replayed,$rawmap];["equal",$rawmap]),
    probe("mutant";0;"map";[.payload,(.replayed|flip(4)),$rawmap];["changed",2,4,4]),
    probe("mutant";1;"map";[.batch,(.log|flip($b+2)),$mapping];["changed",0,2,$b+2]),
    probe("shape";0;"split";[.batch,($lengths|.[0]+=1)];null),
    probe("shape";1;"map";[.batch,.log,($mapping|.[1][0]-=1)];null),
    probe("shape";2;"stop";[.size,(.spans|map(.+[.[1]])|.[1][0]+=1)];null),
    probe("alias";0;"alias";[2,$grants,2,[1,2,3,4,5,1,4]];[2,$bodies,.seen.aliases]),
    probe("alias";1;"alias";[2,$grants,1,[1,5]];["hold"]),
    probe("alias";2;"alias";[2,$grants,2,[1,6]];["hold"]);

def integrity:
    (.base+.spans|sizes) as $widths | (.log|byte_count) as $n | .old_size as $b |
    (.rejected|source_layout) as [$first,$last] |
    (($first[1])+("offer bad p 8"|length)) as $stop |
    probe("suffix";$stop;"stop";[$last[1],[$first+[$first[1]],$last+[$stop]]];
        ["unconsumed",1,$stop,$last[1]]),
    probe("prefix";0;"prefix";[.empty,.seed,.old];["exact",0,$b]),
    probe("prefix";1;"prefix";[.old,.batch,.log];["exact",$b,$n]),
    probe("prefix";2;"diff";[.old+.batch,$widths,.log];["equal"]),
    probe("mutant";2;"prefix";[.old,.batch,(.log|flip($b-1))];["changed",$b-1]),
    probe("mutant";3;"diff";[.log,$widths,(.log|flip($b-1))];["changed",$b-1,(.base|length)-1]),
    probe("mutant";4;"torn";[.old,.batch,(.spans|sizes),(.log|flip($b-1))];["quarantine",0,$n,$b-1]),
    probe("mutant";5;"torn";[.old,.batch,(.spans|sizes),(.log|flip($n-1))];
        ["quarantine",$b+.spans[-1][0],$n-$b-.spans[-1][0],$n-1]),
    probe("mutant";6;"refusal";[.log,$widths,.conflict+.staged];["quarantine",$n,($widths|length),$n]),
    probe("mutant";7;"refusal";[.log,$widths,(.suffix|flip($n-1))];
        ["quarantine",$b+.spans[-1][0],($widths|length)-1,$n-1]),
    (. as $w|[.duplicate,.conflict,.suffix]|to_entries[]|
        probe("refusal";.key;"refusal";[$w.log,$widths,.value];["unchanged",$n,($widths|length)]));

def replies:
    (orders|length) as $n |
    [.added,"",.added[:-2],((.added|one|.added+=1|tojson)+"\n"),.failed] as $acks |
    ($acks|map(acknowledgment($n))) as $flags |
    require($flags==["committed",null,null,null,"refused"];"acknowledgment controls") |
    (. as $w|$flags|to_entries[]|
        probe("ack";.key;"reconcile";[$w.old,$w.batch,$w.log,.value];
            [(if .value=="refused" then "ambiguous" else "already_present" end),false])),
    probe("ack";5;"reconcile";[.old,.batch,.old,null];["missing",false]),
    probe("ack";6;"reconcile";[.old,.batch,.log+.batch,null];["ambiguous",false]),
    probe("ack";7;"reconcile";[.old,.batch,.log[:-2],null];["ambiguous",false]),
    probe("ack";8;"reconcile";[.old,.batch,.old,$flags[0]];["ambiguous",false]),
    probe("ack";9;"reconcile";[.log,.batch,.duplicate,(.again|acknowledgment($n))];["missing",false]),
    probe("ack";10;"reconcile";[.log,.staged,.conflict,(.failed|acknowledgment(3))];["missing",false]),
    probe("ack";11;"reconcile";[.log,.trailing,.suffix,(.malformed|acknowledgment(2))];["missing",false]),
    probe("shape";3;"reconcile";[.old,.batch,.log,"partial"];null);

def checks: identities, integrity, boundaries, replies;

def match_response($case):
    require(.[0]==52 and length==2;$case.op)|.[1]|
    if $case.want==null then
        require(.fault=="shape" and (has("data")|not);$case.op)|"shape"
    else
        require(.n==1 and .fault==null and .next==null and .data==[
            {authority:"none",dispatch:false,preview:$case.want}
        ];$case.op+" "+$case.tag+" \($case.at)")|.data[0].preview
    end;

def verified($cases;$results):
    $results|require(length==($cases|length) and length>0;"Zyme cardinality") |
    require((.[0]|.[1].data[0].dispatch=true|rejected(match_response($cases[0]))) and
        (.[0]|.[1].data[0].preview=[]|rejected(match_response($cases[0]))) and
        (.[0]|del(.[1].data)|rejected(match_response($cases[0])));"Zyme controls") |
    to_entries[] | $cases[.key] as $c |
    {op:$c.op,tag:$c.tag,at:$c.at,observed:(.value|match_response($c))};

def summary($proof):
    ($proof|group_by(.tag)|map({key:.[0].tag,value:length})|from_entries) as $counts |
    ([$proof[]|select(.tag=="cut")|.at]|unique) as $cuts |
    require(($proof|map(.op)|unique|length)==10 and $counts.refusal==3 and $counts.ack==12 and
        $counts.mutated_id==(.spans|length) and ($cuts|length)==$counts.cut and
        ($cuts|length)>=110 and $cuts[0]==0 and $cuts[-1]==.size;"coverage") |
    {v:1,added:[(.base|length),(.spans|length)],bytes:[.old_size,.size,(.log|byte_count)],
        snapshot_reads:(2*.snapshots),mcp_reads:4,receipts:.seen.receipts,refusals:$counts.refusal,
        cuts:($cuts|length),zyme_calls:($proof|length),checks:$counts,corruptions:(.controls+{zyme:3}),
        retry:false,dispatch:false,promote:false};
