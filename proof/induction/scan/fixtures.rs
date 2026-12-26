use super::{Input, Value, from_str, json};

pub type Case = (Vec<Input>, Option<usize>);

pub const LIMIT: usize = 65536;
pub const CALLBACK: (u32, usize) = (91, 53);
pub const SHORT: usize = 11;
pub const PAIRS: usize = 2;

pub fn packets() -> Vec<Value> {
    let mut specs = vec![];
    for (file, mask) in [
        (include_str!("../../../streams/1.json"), 255),
        (include_str!("../../../streams/5.json"), 255),
        (include_str!("../../../streams/0.json"), 12),
        (include_str!("../../../streams/0.json"), 4),
        (include_str!("../../../streams/0.json"), 8),
    ] {
        let mut spec: Value = from_str(file).unwrap();
        assert_eq!(
            &spec.as_array().unwrap()[..3],
            json!([1, 4, []]).as_array().unwrap()
        );
        assert_eq!(spec[3], if mask == 255 { 255 } else { 12 });
        spec[3] = json!(mask);
        specs.push(spec.clone());
        spec[4] = json!(spec[4].as_u64().unwrap() + 2);
        specs.push(spec);
    }
    let contract: Value = from_str(include_str!("scope.json")).unwrap();
    let modes: Vec<_> = specs.iter().map(|spec| json!([spec[3], spec[4]])).collect();
    assert_eq!(json!(modes), contract["differential"]["packet_mask_view"]);
    specs
}

fn rows<const N: usize>(values: [[u64; 4]; N]) -> Vec<Input> {
    values.into_iter().map(|r| Ok(r.to_vec())).collect()
}

pub fn cases(mask: u64) -> [Case; SHORT] {
    let op = if mask == 8 { 3 } else { 2 };
    let deposit = [op, 1, 0, 10];
    let grant = [if mask == 4 { 2 } else { 3 }, 1, 0, 7];
    let bad = [op, 65536, 0, u64::MAX];
    let err = Err((88, 72));
    let last = match mask {
        255 => rows([
            deposit,
            grant,
            [5, 1, 7, 12],
            [6, 2, 7, 0],
            [6, 1, 7, 0],
            [1, 1, 7, 0],
            [7, 1, 2, 15],
            [4, 2, 0, 1],
            [0, 1, 0, 0],
        ]),
        12 => rows([deposit, [4, 1, 0, 1], grant]),
        _ => rows([
            [op, 65535, 0, 1_000_000_000],
            [op, 1, 0, 0],
            [op, 0, 1, 1],
            [op, 0, 0, 1_000_000_001],
            [5 - op, 0, 0, 1],
            grant,
        ]),
    };
    [
        (vec![], None),
        (rows([deposit, bad, grant]), None),
        (
            vec![
                Ok(deposit.to_vec()),
                Ok(bad.to_vec()),
                err.clone(),
                Ok(grant.to_vec()),
            ],
            None,
        ),
        (vec![err.clone(), Ok(deposit.to_vec())], None),
        (
            vec![Ok(deposit.to_vec()), Ok(vec![3, 1, 0]), Ok(grant.to_vec())],
            None,
        ),
        (
            vec![
                Ok(deposit.to_vec()),
                Ok(grant.to_vec()),
                Ok(vec![2, 0, 0, 1, 0]),
            ],
            None,
        ),
        (vec![Ok(vec![u64::MAX, 2, 0, 1]), err.clone()], None),
        (vec![Ok(deposit.to_vec()), err], Some(0)),
        (rows([deposit, bad, grant]), Some(1)),
        (
            vec![
                Ok(deposit.to_vec()),
                Ok(grant.to_vec()),
                Ok(vec![8, 1, 0, 0]),
                Ok(vec![]),
            ],
            Some(2),
        ),
        (last, None),
    ]
}

pub fn collision(mask: u64) -> [Case; PAIRS] {
    let op = if mask == 8 { 3 } else { 2 };
    let deposit = [op, 1, 0, 10];
    [
        (vec![Ok(deposit.to_vec()), Err(CALLBACK)], Some(1)),
        (rows([deposit, [op, 65536, 0, 1]]), Some(1)),
    ]
}

pub fn bound(mask: u64) -> [u64; 4] {
    match mask {
        4 => [2, 65535, 0, 1_000_000_000],
        8 => [3, 65535, 0, 1_000_000_000],
        _ => [2, 0, 0, 1],
    }
}
