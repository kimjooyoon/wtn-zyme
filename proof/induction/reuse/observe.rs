pub(super) fn inspect(p: &Plan) -> (Vec<u16>, usize) {
    let allocation = layout(p);
    let k = p.kernel().unwrap();
    assert!(k.linear.is_none());
    let n = p.graph.code.len();
    let slot = |i: usize| {
        if n < 32 {
            u16::try_from(i).unwrap()
        } else {
            allocation.0[i]
        }
    };
    let size = if n < 32 { n } else { allocation.1 };
    let mut initial = vec![0; size];
    let mut params = vec![];
    let mut code = k.code.iter();
    for (i, &Op(o, a, b)) in p.graph.code.iter().enumerate() {
        let d = slot(i);
        match o {
            1 => initial[d as usize] = a,
            10 => params.push((d, u8::try_from(a).unwrap())),
            _ => {
                let instr = code.next().unwrap();
                assert_eq!(
                    (instr.op, instr.dst, instr.x, instr.y),
                    (o, d, slot(a as usize), slot(b as usize))
                );
            }
        }
    }
    assert!(code.next().is_none());
    assert_eq!(k.regs, initial);
    assert_eq!(k.params, params);
    assert_eq!(
        k.roots,
        p.graph.roots.iter().map(|r| slot(r[1])).collect::<Vec<_>>()
    );
    allocation
}
