use super::{Input, Value, json};

pub type Case = (Vec<Input>, usize);

fn feedback(mask: u8, view: u8, seed: u64) -> Value {
    let mut cells = [0, 1, 2, 3, 4, 5, 6, 9].map(|n| vec![10, n]).to_vec();
    cells.extend([
        vec![1, 1],
        vec![1, 2],
        vec![1, 17],
        vec![35, 0, 8],
        vec![32, 6, 8],
        vec![39, 7, 10],
        vec![40, 5, 8],
        vec![45, 14, 13],
        vec![40, 5, 9],
        vec![45, 16, 6],
        vec![32, 4, 15],
        vec![32, 18, 17],
        vec![54, 11],
        vec![48, 12],
        vec![48, 1],
        vec![48, 2],
        vec![48, 3],
        vec![48, 19],
    ]);
    json!([1, 6, [seed], mask, view, [1, 0, [], cells]])
}

fn wide(view: u8) -> Value {
    let port = if view == 0 { 138 } else { 135 };
    let mut cells = [0, 1, 2, 3, 4, 64, 127, port].map(|n| vec![10, n]).to_vec();
    cells.extend([
        vec![1, 1],
        vec![35, 0, 8],
        vec![32, 5, 8],
        vec![32, 4, 6],
        vec![54, 9],
        vec![48, 10],
    ]);
    cells.extend(vec![vec![48, 7]; 63]);
    cells.extend([1, 2, 3, 11].map(|n| vec![48, n]));
    json!([1, 64, vec![0; 64], 255, view, [1, 0, [], cells]])
}

fn row(nums: [u64; 6]) -> Input {
    Ok(nums.to_vec())
}

pub fn instances() -> Vec<(Value, Vec<Case>)> {
    let deposit = [1, 2, 1, 0, 10, 0];
    let skip = [0, 4, 1, 0, 2, 1];
    let reject = [1, 2, 65536, 0, 4, 0];
    let tail = [1, 2, 1, 0, 1, 1];
    let mixed = [
        deposit,
        [1, 3, 1, 0, 7, 0],
        [1, 5, 1, 8, 12, 0],
        [1, 6, 2, 8, 0, 0],
        skip,
        [1, 6, 1, 8, 0, 0],
        [1, 7, 1, 2, 13, 0],
        [1, 4, 2, 0, 0, 2],
        tail,
    ];
    let mut out = vec![];
    for (mask, view) in [(255, 0), (255, 1), (12, 1)] {
        let ok = if mask == 255 {
            mixed.map(row).to_vec()
        } else {
            [deposit, skip, reject, tail, [1, 3, 2, 0, 1, 2]]
                .map(row)
                .to_vec()
        };
        let cases = vec![
            (ok, 500),
            ([deposit, skip, reject, tail].map(row).to_vec(), 14),
            (vec![row(deposit), row(skip), Err((88, 72)), row(tail)], 500),
            (
                vec![row(deposit), row([0, 2, 1, 0, u64::MAX, 2]), Err((88, 72))],
                500,
            ),
            (
                vec![row(skip), row(deposit), row([1, 8, 1, 0, 1, 0]), Ok(vec![])],
                500,
            ),
            (vec![row(skip), row(skip)], 0),
            (vec![row(deposit), row(skip), Ok(vec![])], 500),
        ];
        for hidden in [0, 2] {
            out.push((feedback(mask, view + hidden, 0), cases.clone()));
        }
    }
    let fixed = serde_json::from_str(include_str!("../../../streams/2.json")).unwrap();
    let rows = [[1, 10], [2, 2], [1, 0], [3, 1]]
        .map(|r| Ok(r.to_vec()))
        .to_vec();
    out.push((fixed, vec![(rows, 0), (vec![], 0)]));
    for (mask, op) in [(4, 2), (8, 3)] {
        let bad = [1, op, 65536, 0, 1, 0];
        let spend = [1, op, 1, 0, 1, 2];
        let denied = [1, 5 - op, 1, 0, 1, 0];
        let cases = vec![
            ([bad, skip, spend, bad, spend].map(row).to_vec(), 500),
            ([spend, denied].map(row).to_vec(), 500),
        ];
        out.push((feedback(mask, 1, 11), cases));
    }
    for view in [0, 1] {
        let rows = [(2, 25), (4, 7), (0, 0), (4, 30), (2, 2), (2, 2), (2, 2)]
            .into_iter()
            .map(|(op, n)| {
                let mut r = vec![u64::from(op != 0), op, 1, 0, n];
                r.resize(64, 0);
                Ok(r)
            })
            .collect();
        out.push((wide(view), vec![(rows, 500)]));
    }
    out
}
