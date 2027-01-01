#[rustfmt::skip]
const _: () = assert!(matches!(super::COMPARE, [130, 10, 0, 35, 129, 10, 1, 10, 2, 37, 10, 3, 37, 10, 4, 37, 10, 5, 37, 35, 41, 10, 0, 128, 40, 133, 10, 1, 129, 40, 131, 45, 43, 45, 10, 0, 129, 40, 129, 10, 1, 129, 40, 130, 10, 2, 129, 40, 131, 45, 32, 45, 32, 45, 32, 10, 0, 130, 40, 129, 10, 1, 129, 40, 131, 10, 3, 129, 40, 10, 4, 129, 40, 41, 10, 5, 129, 40, 41, 10, 6, 129, 35, 41, 10, 8, 10, 6, 43, 129, 40, 41, 10, 9, 10, 7, 43, 129, 40, 41, 131, 45, 32, 45, 32, 45, 32, 45, 48]));

#[inline]
pub(super) fn compare(row: &[u64; 10]) -> Option<[u64; 1]> {
    let v0 = 2u64;
    let v1 = row[0];
    let v2 = crate::calc(35, v0, v1)?;
    let v3 = 1u64;
    let v4 = row[1];
    let v5 = row[2];
    let v6 = crate::calc(37, v4, v5)?;
    let v7 = row[3];
    let v8 = crate::calc(37, v6, v7)?;
    let v9 = row[4];
    let v10 = crate::calc(37, v8, v9)?;
    let v11 = row[5];
    let v12 = crate::calc(37, v10, v11)?;
    let v13 = crate::calc(35, v3, v12)?;
    let v14 = crate::calc(41, v2, v13)?;
    let v15 = 0u64;
    let v16 = crate::calc(40, v1, v15)?;
    let v17 = 5u64;
    let v18 = crate::calc(40, v4, v3)?;
    let v19 = 3u64;
    let v20 = crate::calc(45, v18, v19)?;
    let v21 = crate::calc(43, v17, v20)?;
    let v22 = crate::calc(45, v16, v21)?;
    let v23 = crate::calc(40, v1, v3)?;
    let v24 = crate::calc(40, v5, v3)?;
    let v25 = crate::calc(45, v24, v19)?;
    let v26 = crate::calc(32, v0, v25)?;
    let v27 = crate::calc(45, v18, v26)?;
    let v28 = crate::calc(32, v3, v27)?;
    let v29 = crate::calc(45, v23, v28)?;
    let v30 = crate::calc(32, v22, v29)?;
    let v31 = crate::calc(40, v1, v0)?;
    let v32 = crate::calc(40, v7, v3)?;
    let v33 = crate::calc(40, v9, v3)?;
    let v34 = crate::calc(41, v32, v33)?;
    let v35 = crate::calc(40, v11, v3)?;
    let v36 = crate::calc(41, v34, v35)?;
    let v37 = row[6];
    let v38 = crate::calc(35, v37, v3)?;
    let v39 = crate::calc(41, v36, v38)?;
    let v40 = row[8];
    let v41 = crate::calc(43, v40, v37)?;
    let v42 = crate::calc(40, v41, v3)?;
    let v43 = crate::calc(41, v39, v42)?;
    let v44 = row[9];
    let v45 = row[7];
    let v46 = crate::calc(43, v44, v45)?;
    let v47 = crate::calc(40, v46, v3)?;
    let v48 = crate::calc(41, v43, v47)?;
    let v49 = crate::calc(45, v48, v19)?;
    let v50 = crate::calc(32, v19, v49)?;
    let v51 = crate::calc(45, v18, v50)?;
    let v52 = crate::calc(32, v3, v51)?;
    let v53 = crate::calc(45, v31, v52)?;
    let v54 = crate::calc(32, v30, v53)?;
    let v55 = crate::calc(45, v14, v54)?;
    Some([v55])
}

#[rustfmt::skip]
const _: () = assert!(matches!(super::NEXT, [10, 0, 133, 40, 10, 0, 135, 40, 42, 4, 128, 128, 40, 46, 10, 1, 45, 5, 10, 2, 45, 37, 10, 1, 193, 40, 10, 3, 129, 40, 42, 193, 45, 37, 48]));

#[inline]
pub(super) fn next(row: &[u64; 4]) -> Option<[u64; 1]> {
    let v0 = row[0];
    let v1 = 5u64;
    let v2 = crate::calc(40, v0, v1)?;
    let v3 = 7u64;
    let v4 = crate::calc(40, v0, v3)?;
    let v5 = crate::calc(42, v2, v4)?;
    let v6 = 0u64;
    let v7 = crate::calc(40, v6, v6)?;
    let v8 = crate::calc(46, v5, v7)?;
    let v9 = row[1];
    let v10 = crate::calc(45, v8, v9)?;
    let v11 = row[2];
    let v12 = crate::calc(45, v5, v11)?;
    let v13 = crate::calc(37, v10, v12)?;
    let v14 = 65u64;
    let v15 = crate::calc(40, v9, v14)?;
    let v16 = row[3];
    let v17 = 1u64;
    let v18 = crate::calc(40, v16, v17)?;
    let v19 = crate::calc(42, v15, v18)?;
    let v20 = crate::calc(45, v19, v14)?;
    let v21 = crate::calc(37, v13, v20)?;
    Some([v21])
}
