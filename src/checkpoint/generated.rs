#[rustfmt::skip]
const _: () = assert!(matches!(super::ADVANCE, [10, 0, 129, 35, 10, 2, 10, 0, 43, 129, 40, 41, 10, 3, 10, 1, 43, 129, 40, 41, 129, 45, 48]));

#[inline]
pub(super) fn advance(row: &[u64; 4]) -> Option<[u64; 1]> {
    let v0 = row[0];
    let v1 = 1u64;
    let v2 = crate::calc(35, v0, v1)?;
    let v3 = row[2];
    let v4 = crate::calc(43, v3, v0)?;
    let v5 = crate::calc(40, v4, v1)?;
    let v6 = crate::calc(41, v2, v5)?;
    let v7 = row[3];
    let v8 = row[1];
    let v9 = crate::calc(43, v7, v8)?;
    let v10 = crate::calc(40, v9, v1)?;
    let v11 = crate::calc(41, v6, v10)?;
    let v12 = crate::calc(45, v11, v1)?;
    Some([v12])
}

#[rustfmt::skip]
const _: () = assert!(matches!(super::OBSERVE, [1, 211, 254, 255, 255, 255, 255, 255, 255, 10, 0, 35, 10, 1, 10, 0, 35, 41, 10, 3, 10, 1, 35, 41, 10, 2, 10, 3, 43, 129, 35, 41, 1, 44, 1, 0, 0, 0, 0, 0, 0, 10, 2, 10, 0, 43, 35, 41, 10, 2, 10, 0, 43, 10, 4, 43, 129, 35, 41, 129, 45, 10, 0, 1, 212, 254, 255, 255, 255, 255, 255, 255, 35, 130, 45, 32, 48]));

#[inline]
pub(super) fn observe(row: &[u64; 5]) -> Option<[u64; 1]> {
    let v0 = 18446744073709551315u64;
    let v1 = row[0];
    let v2 = crate::calc(35, v0, v1)?;
    let v3 = row[1];
    let v4 = crate::calc(35, v3, v1)?;
    let v5 = crate::calc(41, v2, v4)?;
    let v6 = row[3];
    let v7 = crate::calc(35, v6, v3)?;
    let v8 = crate::calc(41, v5, v7)?;
    let v9 = row[2];
    let v10 = crate::calc(43, v9, v6)?;
    let v11 = 1u64;
    let v12 = crate::calc(35, v10, v11)?;
    let v13 = crate::calc(41, v8, v12)?;
    let v14 = 300u64;
    let v15 = crate::calc(43, v9, v1)?;
    let v16 = crate::calc(35, v14, v15)?;
    let v17 = crate::calc(41, v13, v16)?;
    let v18 = row[4];
    let v19 = crate::calc(43, v15, v18)?;
    let v20 = crate::calc(35, v19, v11)?;
    let v21 = crate::calc(41, v17, v20)?;
    let v22 = crate::calc(45, v21, v11)?;
    let v23 = 18446744073709551316u64;
    let v24 = crate::calc(35, v1, v23)?;
    let v25 = 2u64;
    let v26 = crate::calc(45, v24, v25)?;
    let v27 = crate::calc(32, v22, v26)?;
    Some([v27])
}
