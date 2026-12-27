def check($condition;$why):
    if $condition then . else error("octets: \($why)") end;

def protocols: "2025-11-25", "2026-07-28";
def stale($pin): (if $pin[:1]=="a" then "b" else "a" end)+$pin[1:];
def job($key;$op;$args;$want): {key:$key,op:("body_"+$op),args:$args,want:$want};

def verify($jobs;$results):
    $results | check(length==($jobs|length) and length>0;"Zyme cardinality") |
    to_entries[] | $jobs[.key] as $j | .value |
    check(.[0]==52 and length==2;$j.key) | .[1] |
    if $j.want==null then
        check(.fault=="shape" and (has("data")|not);$j.key) | {rejected:.fault}
    else
        check(.fault==null and .next==null and .n==1 and .data==[
            {authority:"none",dispatch:false,preview:$j.want}
        ];$j.key) | .data[0].preview
    end | {key:$j.key,op:$j.op,value:.};

def expected($v;$method;$extra):
    {method:$method,arguments:({original:true}+
        (if $method=="claims" then {include_text:true} else {} end)+$extra)}+
    if $v=="2025-11-25" then {initialize:{protocolVersion:$v}}
    else {_meta:{"io.modelcontextprotocol/protocolVersion":$v,"io.modelcontextprotocol/clientCapabilities":{}}} end;

def setup($rows;$pin):
    protocols as $v | [$v,true] as $peer |
    ($rows|map([.id,.at])) as $approved | ($rows|map([$pin,.id,.at])) as $keys |
    job($v+"/read";"mode";[$peer,"read","body"];expected($v;"read";{})),
    job($v+"/hold";"mode";[[$v,false],"read","body"];{hold:"original_required"}),
    (("reads","claims") as $m |
        [$peer,$m,$pin,$approved,$keys] as $args |
        job($v+"/"+$m;"bind";$args;expected($v;$m;{revision:$pin,ids:($rows|map(.id))})),
        job($v+"/"+$m+"/stale";"bind";($args|.[4][0][0]=stale($pin));null),
        job($v+"/"+$m+"/offset";"bind";($args|.[4][0][2]+=1);null));

def call($id;$p;$args):
    {jsonrpc:"2.0",id:$id,method:"tools/call",
        params:({name:$p.method,arguments:$args}+
            (if $p._meta then {_meta:$p._meta} else {} end))};

def rpc($v;$plans):
    (INDEX($plans[];.key)) as $p |
    $p[$v+"/read"].value as $read | $p[$v+"/reads"].value as $reads | $p[$v+"/claims"].value as $claims |
    (if $read.initialize then
        {jsonrpc:"2.0",id:"init",method:"initialize",
          params:($read.initialize+{capabilities:{},clientInfo:{name:"zyme",version:"1"}})},
        {jsonrpc:"2.0",method:"notifications/initialized"}
    else empty end),
    call("head";($read|.method="ledger_head");{}),
    call("reads";$reads;$reads.arguments), call("claims";$claims;$claims.arguments),
    call("stale";$reads;($reads.arguments|.revision|=stale(.))),
    call("same";$reads;($reads.arguments+{same_text:true})),
    call("legacy";$reads;($reads.arguments|del(.original)|.same_text=true)),
    ($reads.arguments.ids[] as $id |
        call("read/"+$id;$read;($read.arguments+{id:$id})),
        call("display/"+$id;$read;{id:$id}),
        call("reads/"+$id;$reads;($reads.arguments|.ids=[$id])),
        call("claims/"+$id;$claims;($claims.arguments|.ids=[$id])));

def denial($row): {withheld:"not_paid",bytes:$row.size,sha256:$row.sha};
def original: if .binary then {hex:.hex} else .text end;
def display: if .binary then .hex else .text end;

def indexed($rows;$exact):
    reduce $rows[] as $r ({anchors:{},items:[]};
        if $r.visible then
            ($r|if $exact then original else display end) as $literal |
            ($literal|tojson) as $key |
            (.anchors[$key] // $literal) as $item |
            .anchors[$key] //= (.items|length) | .items+=[$item]
        else .items+=[denial($r)] end) | .items;

def results($version;$q;$a):
    $a | check(map(.id)==[$q[]|select(has("id"))|.id];"RPC order") |
    check(all(.[];.jsonrpc=="2.0" and .error==null and (.result|type)=="object" and
        .result.resultType==(if $version=="2026-07-28" then "complete" else null end));"RPC envelope") |
    map({key:.id,value:.result}) | from_entries |
    check((if $version=="2025-11-25" then .init.protocolVersion==$version else .init==null end);"protocol") |
    check(.stale.isError==true and .stale.structuredContent==null and
        (.stale.content[0].text|contains("ledger_changed"));"stale revision") |
    del(.init,.stale) |
    check(all(.[]; (.structuredContent|type)=="object" and
        ((.isError==true)==(.structuredContent.refusal=="not_paid")) and
        (.content|length)==1 and .content[0].type=="text" and
        (.content[0].text|fromjson)==.structuredContent and
        (.content[0].text|utf8bytelength)==(.structuredContent|tojson|utf8bytelength));"structured replies") |
    map_values(.structuredContent);

def single($c;$row;$pin):
    $row.id as $id | $c["read/"+$id] as $one | $c["display/"+$id] as $view |
    $c["reads/"+$id] as $many | $c["claims/"+$id] as $claims |
    $many.items[0] as $batch | $claims.items[0] as $claim |
    $row | check($many.revision==$pin and $claims.revision==$pin and
        ($many.items|length)==1 and ($claims.items|length)==1 and
        $claim.claim==$id and $claim.phase=="paid" and $claim.payer==.payer and $claim.by=="maker" and
        $claim.text==$batch;"singleton "+$id) |
    if .visible then
        check($batch==original and $one=={value:original} and $view=={value:display};"literal "+$id)
    else
        check($batch==denial(.) and $one==$view and ($one.message|type)=="string" and
            ($one|del(.message))=={refusal:"not_paid",bytes:.size,sha256:.sha};"withheld "+$id)
    end |
    .+{source:[$pin,.id,.at],identity:[.size,.sha],phase:$claim.phase,
       view:["display",($view.value//$view)],
       routes:[
         ["read",($one|tojson|utf8bytelength),["original",($one.value//$one)]],
         ["reads",($many|tojson|utf8bytelength),["original",$batch]],
         ["claims",($claims|tojson|utf8bytelength),["original",$claim.text]]
       ]};

def witness($version;$who;$pin;$rows;$requests;$answers):
    results($version;$requests;$answers) as $c |
    ($rows|map(.visible=($who=="maker" or $who==.payer))) as $r |
    $c | check([.head,.reads,.claims,.same,.legacy]|all(.revision==$pin);"head") |
    check(.same.items==indexed($r;true) and .legacy.items==indexed($r;false);"alias visibility") |
    check(.reads.items==[$r[].id as $id|$c["reads/"+$id].items[0]] and
        .claims.items==[$r[].id as $id|$c["claims/"+$id].items[0]];"batch order") |
    {key:($version+"/"+$who),peer:[$version,true],pin:$pin,rows:[$r[]|single($c;.;$pin)],
     calls:([$requests[]|select(.method=="tools/call")]|length)};

def cases($w;$r):
    ($w.key+"/"+$r.id+"/") as $k | $r.source as $key |
    ($r.routes[] as [$method,$cost,$reply] |
        job($k+$method;"compare";[$key,$r.hex,$reply];
            if $r.visible then [$key,"equal",$r.identity] else [$key,"withheld"] end)),
    job($k+"display";"compare";[$key,$r.hex,$r.view];
        [$key,(if $r.visible then "original_read_needed" else "withheld" end)]),
    (range(3) as $i | $r.routes[$i] as [$method,$cost,$reply] |
        (if $i==0 then null else $w.pin end) as $pin |
        (if $i==2 then "claim_body" else "body" end) as $need |
        job($k+"route/"+$method;"route";[$w.peer,$need,$r.visible,$r.identity,$pin,($r.routes|reverse)];
            if $r.visible then
                expected($w.peer[0];$method;if $pin then {revision:$pin} else {} end)+{bytes:$cost}
            else {hold:"missing_scope"} end)),
    (if $r.visible and ($r.id=="bin" or $r.id=="text") then
        ($w.rows[]|select(.id==(if $r.id=="bin" then "text" else "bin" end))) as $other |
        job($k+"collision";"compare";[$key,$r.hex,$other.routes[0][2]];[$key,"different",$other.identity]),
        job($k+"collision-route";"route";[$w.peer,"body",true,$r.identity,null,
            [["read",$r.routes[0][1],$r.view],$other.routes[1]]];{hold:"no_exact_route"})
    else empty end),
    (if $r.visible and $r.id=="invalid" then
        $r.routes[0][2][1].hex as $hex |
        [$key,($r.at+3),[[192,128,0],3,false],$r.sha] as $expected |
        job($k+"decode";"decode";[$key,8,3,[[8,0,$hex[:1]],[8,1,$hex[1:4]],[8,4,$hex[4:]]]];$expected),
        job($k+"assemble";"assemble";[$key,3,[[0,$hex[:4]],[2,$hex[4:]]]];$expected)
    else empty end);

def compare($w):
    ($w.rows|map(select(.visible|not))) as $hidden |
    ($w.rows[]|cases($w;.)),
    (if ($hidden|length)>0 then
        (0,1) as $i |
        job($w.key+"/denials/\($i)";"denials";[
            ($hidden|map([.id,.identity])),
            ($hidden|reverse|map([.id,.routes[$i][2][1]]))
        ];{reasons:($hidden|map("missing_scope")),requests:[]})
    else empty end),
    job($w.key+"/changes";"changes";[
        ($w.rows|map([.source,[[.size,(if .id=="bin" then stale(.sha) else .sha end)]]])),
        ($w.rows|reverse|map([.source,.routes[1][2]]))
    ];{mismatches:[$w.rows[]|select(.visible and .id=="bin")|[.id,.at,(.at+.size)]],
       unresolved:($hidden|map(.id))});

def join_results($w;$decisions):
    ($w.key+"/") as $k |
    (INDEX($decisions[];.key)) as $index |
    job($k+"join";"claims";[
        ($w.rows|reverse|map($index[$k+.id+"/read"].value)),true,
        ($w.rows|map([.source,.phase,.identity,.visible,.routes[2][2]]))
    ];{
        reusable:[$w.rows[]|select(.visible)|[.id,.phase,.identity]],
        unresolved:[$w.rows[]|select(.visible|not)|.id]
    }),
    ($w.rows[]|select(.id=="invalid" and .visible)|
        job($k+"review";"review";[$index[$k+"invalid/decode"].value[2],"auto"];["digest",.sha]),
        job($k+"hold-text";"review";[$index[$k+"invalid/assemble"].value[2],"text"];{hold:"invalid_utf8"})),
    ($w.rows[]|select(.id=="text" and .visible)|.routes[0][2][1] as $text |
        job($k+"review-text";"review";[[($text|explode),.size,true],"auto"];["text",$text]));

def report($seen;$proof):
    [$seen[].rows[]] as $cases |
    ($proof|group_by(.op)|map({key:.[0].op,value:length})|from_entries) as $ops |
    check(($seen|map(.key))==[protocols as $v|("p","maker","anonymous")|$v+"/"+.];"sessions") |
    check(($cases|length)==36 and ($ops|length)==10 and
        all($seen[];(.rows|map(.id))==["private","bin","text","escaped","invalid","limit"] and
            .rows[-1].size==4096 and .rows[1].hex=="ff" and .rows[2].hex=="6666") and
        ($proof|map(.key)|unique|length)==($proof|length);"coverage") |
    {v:1,protocols:[protocols],sessions:($seen|length),cases:($cases|length),
     visible:([$cases[]|select(.visible)]|length),withheld:([$cases[]|select(.visible|not)]|length),
     limit4096:([$cases[]|select(.size==4096)]|length),
     wtn_calls:([$seen[].calls]|add),stale_rejected:($seen|length),
     zyme_calls:($proof|length),shape_rejected:([$proof[]|select(.value=={rejected:"shape"})]|length),
     ops:$ops,authority:"none",dispatch:false};
