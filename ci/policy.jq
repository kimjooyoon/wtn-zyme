def edge:
    .dag[3] | to_entries[] | .key as $node | .value as $term |
    if $term[0]==1 or $term[0]==10 then empty
    elif $term[0]>=32 and $term[0]<=46 or $term[0]==48 then
        range(1; $term|length) as $port | [$node, $term[0]*8+$port, $term[$port]]
    else error("unbound") end;
$jobs[0] as $decl |
select(length==($decl|length) and length>0) |
[range(length) as $i | .[$i] as $product | $decl[$i] |
    if $product==[19,$product[1],(.fields|length),[],0,[]] and ($product[1]|length)>0 then
        [.v, [($product[1]|length),(.fields|length),(.results|length),(.dag[3]|length)],[edge]]
    else error("product") end]
