def positive: type=="number" and floor==. and .>0;
def digest: type=="string" and test("^[0-9a-f]{64}$");
def ordered($rows;$n):
    ($rows|type=="array" and length==$n) and ($n%2)==1
    and all($rows|to_entries[]; .value as $v |
        ($v|type=="array" and length==3) and $v[0]==(.key%2) and ($v[1]|positive) and ($v[2]|positive));
def checked($rows;$median;$n):
    ordered($rows;$n)
    and $median==[0,1|. as $side|[$rows[]|if .[0]==$side then .[1] else .[2] end]|sort|.[$n/2|floor]];
$host[0].clock as $c |
all(.confirmation.metrics[];
    (.samples|length)==2 and checked(.samples[0];.ns;$c.runs) and checked(.samples[1];.rss;$c.rss)
    and ordered(.idle;$c.rss)
    and .above_idle==(([.samples[1][]|.[1:][]]|min) > ([.idle[]|.[1:][]]|max))
    and (.pair|length)==4 and all(.pair[];digest) and (.raw|digest)
    and (.size|length)==5 and all(.size[];positive)
    and .met==[.ns[0]>=.ns[1]*$c.goal[0],(.above_idle and .rss[0]>=.rss[1]*$c.goal[1]),
        .size[0]>=.size[1]*$c.goal[2],.size[2]>=.size[3]*$c.goal[2]])
