def sha: type=="string" and test("^[0-9a-f]{64}$");
def count_ok: type=="number" and floor==. and .>=0 and .<100000;
def build($kind;$phase;$source;$loaded):
    .v==1 and .kind==$kind and .phase==$phase and .source==$source and
    .binaries==$loaded and (.binaries|type=="array" and length==2 and all(sha)) and
    (.group|sha) and (.restored|type=="boolean") and
    .fields==["bin","external","external_fresh","path","path_fresh"] and
    (.units|type=="array" and map(.[0])==["wtn","received","received_check"] and
      all(type=="array" and length==5 and (.[1:]|all(count_ok)) and
          .[1]>=.[2] and .[3]>.[4] and (.[0]=="received_check" or .[4]==0)));
. as [$a,$b,$v,$w] |
[$v2[0].source,$v2[0].base] as $current |
[$v1[0].wtn.source,$v1[0].source[0]] as $prior |
select(length==4 and ($v1|length)==1 and ($v2|length)==1 and
    $a.v==26 and [$a.source,$a.base]==$current and
    $b.ok==true and $b.selector==25 and $b.source[1:]==$prior and
    ($v|build(26;1187;$current;$a.loaded)) and ($w|build(25;1188;$prior;$b.loaded)) and
    $v.restored==false and $w.restored==($v.group==$w.group) and
    $v.units[0][2]==0 and ($w.restored or $w.units[0][2]==0)) |
{v:1,builds:[$v,$w],edge:(if $w.restored then [$v.phase,$w.phase,$v.group] else null end)}
