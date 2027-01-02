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

#[rustfmt::skip]
const _: () = assert!(matches!(super::QUORUM, [134, 10, 0, 35, 10, 1, 129, 35, 41, 10, 3, 10, 1, 35, 41, 10, 2, 10, 3, 35, 41, 192, 10, 2, 35, 41, 10, 3, 10, 5, 40, 41, 10, 0, 134, 40, 10, 4, 128, 40, 10, 2, 131, 35, 41, 10, 1, 10, 2, 192, 36, 130, 34, 131, 38, 129, 32, 35, 41, 41, 133, 10, 0, 35, 10, 4, 10, 2, 40, 41, 42, 41, 10, 0, 130, 40, 10, 0, 132, 35, 42, 10, 1, 131, 40, 10, 2, 131, 40, 41, 42, 41, 129, 45, 48]));

#[inline]
pub(super) fn quorum(row: &[u64; 6]) -> Option<[u64; 1]> {
    let v0 = 6u64;
    let v1 = row[0];
    let v2 = crate::calc(35, v0, v1)?;
    let v3 = row[1];
    let v4 = 1u64;
    let v5 = crate::calc(35, v3, v4)?;
    let v6 = crate::calc(41, v2, v5)?;
    let v7 = row[3];
    let v8 = crate::calc(35, v7, v3)?;
    let v9 = crate::calc(41, v6, v8)?;
    let v10 = row[2];
    let v11 = crate::calc(35, v10, v7)?;
    let v12 = crate::calc(41, v9, v11)?;
    let v13 = 64u64;
    let v14 = crate::calc(35, v13, v10)?;
    let v15 = crate::calc(41, v12, v14)?;
    let v16 = row[5];
    let v17 = crate::calc(40, v7, v16)?;
    let v18 = crate::calc(41, v15, v17)?;
    let v19 = crate::calc(40, v1, v0)?;
    let v20 = row[4];
    let v21 = 0u64;
    let v22 = crate::calc(40, v20, v21)?;
    let v23 = 3u64;
    let v24 = crate::calc(35, v10, v23)?;
    let v25 = crate::calc(41, v22, v24)?;
    let v26 = crate::calc(36, v10, v13)?;
    let v27 = 2u64;
    let v28 = crate::calc(34, v26, v27)?;
    let v29 = crate::calc(38, v28, v23)?;
    let v30 = crate::calc(32, v29, v4)?;
    let v31 = crate::calc(35, v3, v30)?;
    let v32 = crate::calc(41, v25, v31)?;
    let v33 = crate::calc(41, v19, v32)?;
    let v34 = 5u64;
    let v35 = crate::calc(35, v34, v1)?;
    let v36 = crate::calc(40, v20, v10)?;
    let v37 = crate::calc(41, v35, v36)?;
    let v38 = crate::calc(42, v33, v37)?;
    let v39 = crate::calc(41, v18, v38)?;
    let v40 = crate::calc(40, v1, v27)?;
    let v41 = 4u64;
    let v42 = crate::calc(35, v1, v41)?;
    let v43 = crate::calc(42, v40, v42)?;
    let v44 = crate::calc(40, v3, v23)?;
    let v45 = crate::calc(40, v10, v23)?;
    let v46 = crate::calc(41, v44, v45)?;
    let v47 = crate::calc(42, v43, v46)?;
    let v48 = crate::calc(41, v39, v47)?;
    let v49 = crate::calc(45, v48, v4)?;
    Some([v49])
}

#[rustfmt::skip]
const _: () = assert!(matches!(super::APPOINT, [10, 0, 129, 35, 142, 10, 0, 35, 41, 10, 1, 129, 35, 41, 10, 3, 10, 1, 35, 41, 10, 2, 10, 3, 35, 41, 192, 10, 2, 35, 41, 10, 3, 10, 4, 40, 41, 131, 10, 0, 35, 10, 3, 10, 2, 40, 42, 41, 10, 0, 132, 40, 10, 0, 133, 40, 42, 10, 0, 137, 40, 42, 129, 129, 40, 46, 10, 1, 131, 40, 10, 2, 131, 40, 41, 42, 41, 10, 0, 138, 40, 129, 129, 40, 46, 10, 2, 131, 35, 10, 1, 10, 2, 192, 36, 130, 34, 131, 38, 129, 32, 35, 41, 42, 41, 129, 45, 48]));

#[inline]
pub(super) fn appoint(row: &[u64; 5]) -> Option<[u64; 1]> {
    let v0 = row[0];
    let v1 = 1u64;
    let v2 = crate::calc(35, v0, v1)?;
    let v3 = 14u64;
    let v4 = crate::calc(35, v3, v0)?;
    let v5 = crate::calc(41, v2, v4)?;
    let v6 = row[1];
    let v7 = crate::calc(35, v6, v1)?;
    let v8 = crate::calc(41, v5, v7)?;
    let v9 = row[3];
    let v10 = crate::calc(35, v9, v6)?;
    let v11 = crate::calc(41, v8, v10)?;
    let v12 = row[2];
    let v13 = crate::calc(35, v12, v9)?;
    let v14 = crate::calc(41, v11, v13)?;
    let v15 = 64u64;
    let v16 = crate::calc(35, v15, v12)?;
    let v17 = crate::calc(41, v14, v16)?;
    let v18 = row[4];
    let v19 = crate::calc(40, v9, v18)?;
    let v20 = crate::calc(41, v17, v19)?;
    let v21 = 3u64;
    let v22 = crate::calc(35, v21, v0)?;
    let v23 = crate::calc(40, v9, v12)?;
    let v24 = crate::calc(42, v22, v23)?;
    let v25 = crate::calc(41, v20, v24)?;
    let v26 = 4u64;
    let v27 = crate::calc(40, v0, v26)?;
    let v28 = 5u64;
    let v29 = crate::calc(40, v0, v28)?;
    let v30 = crate::calc(42, v27, v29)?;
    let v31 = 9u64;
    let v32 = crate::calc(40, v0, v31)?;
    let v33 = crate::calc(42, v30, v32)?;
    let v34 = crate::calc(40, v1, v1)?;
    let v35 = crate::calc(46, v33, v34)?;
    let v36 = crate::calc(40, v6, v21)?;
    let v37 = crate::calc(40, v12, v21)?;
    let v38 = crate::calc(41, v36, v37)?;
    let v39 = crate::calc(42, v35, v38)?;
    let v40 = crate::calc(41, v25, v39)?;
    let v41 = 10u64;
    let v42 = crate::calc(40, v0, v41)?;
    let v43 = crate::calc(46, v42, v34)?;
    let v44 = crate::calc(35, v12, v21)?;
    let v45 = crate::calc(36, v12, v15)?;
    let v46 = 2u64;
    let v47 = crate::calc(34, v45, v46)?;
    let v48 = crate::calc(38, v47, v21)?;
    let v49 = crate::calc(32, v48, v1)?;
    let v50 = crate::calc(35, v6, v49)?;
    let v51 = crate::calc(41, v44, v50)?;
    let v52 = crate::calc(42, v43, v51)?;
    let v53 = crate::calc(41, v40, v52)?;
    let v54 = crate::calc(45, v53, v1)?;
    Some([v54])
}

#[rustfmt::skip]
const _: () = assert!(matches!(super::OPENING, [10, 0, 129, 40, 10, 1, 131, 40, 41, 10, 2, 1, 0, 160, 114, 78, 24, 9, 0, 0, 40, 41, 10, 3, 10, 4, 40, 41, 10, 2, 10, 3, 43, 10, 4, 40, 41, 10, 5, 128, 40, 41, 10, 6, 128, 40, 41, 10, 7, 128, 40, 41, 10, 8, 128, 40, 41, 10, 9, 128, 40, 41, 129, 45, 48]));

#[inline]
pub(super) fn opening(row: &[u64; 10]) -> Option<[u64; 1]> {
    let v0 = row[0];
    let v1 = 1u64;
    let v2 = crate::calc(40, v0, v1)?;
    let v3 = row[1];
    let v4 = 3u64;
    let v5 = crate::calc(40, v3, v4)?;
    let v6 = crate::calc(41, v2, v5)?;
    let v7 = row[2];
    let v8 = 10000000000000u64;
    let v9 = crate::calc(40, v7, v8)?;
    let v10 = crate::calc(41, v6, v9)?;
    let v11 = row[3];
    let v12 = row[4];
    let v13 = crate::calc(40, v11, v12)?;
    let v14 = crate::calc(41, v10, v13)?;
    let v15 = crate::calc(43, v7, v11)?;
    let v16 = crate::calc(40, v15, v12)?;
    let v17 = crate::calc(41, v14, v16)?;
    let v18 = row[5];
    let v19 = 0u64;
    let v20 = crate::calc(40, v18, v19)?;
    let v21 = crate::calc(41, v17, v20)?;
    let v22 = row[6];
    let v23 = crate::calc(40, v22, v19)?;
    let v24 = crate::calc(41, v21, v23)?;
    let v25 = row[7];
    let v26 = crate::calc(40, v25, v19)?;
    let v27 = crate::calc(41, v24, v26)?;
    let v28 = row[8];
    let v29 = crate::calc(40, v28, v19)?;
    let v30 = crate::calc(41, v27, v29)?;
    let v31 = row[9];
    let v32 = crate::calc(40, v31, v19)?;
    let v33 = crate::calc(41, v30, v32)?;
    let v34 = crate::calc(45, v33, v1)?;
    Some([v34])
}

#[rustfmt::skip]
const _: () = assert!(matches!(super::IMAGES, [10, 0, 10, 1, 37, 10, 2, 37, 10, 3, 37, 10, 4, 37, 10, 5, 37, 10, 6, 37, 10, 7, 37, 10, 8, 37, 4, 128, 40, 129, 45, 5, 129, 40, 10, 0, 10, 1, 37, 10, 2, 37, 10, 3, 37, 129, 40, 129, 45, 130, 32, 45, 32, 48]));

#[inline]
pub(super) fn images(row: &[u64; 9]) -> Option<[u64; 1]> {
    let v0 = row[0];
    let v1 = row[1];
    let v2 = crate::calc(37, v0, v1)?;
    let v3 = row[2];
    let v4 = crate::calc(37, v2, v3)?;
    let v5 = row[3];
    let v6 = crate::calc(37, v4, v5)?;
    let v7 = row[4];
    let v8 = crate::calc(37, v6, v7)?;
    let v9 = row[5];
    let v10 = crate::calc(37, v8, v9)?;
    let v11 = row[6];
    let v12 = crate::calc(37, v10, v11)?;
    let v13 = row[7];
    let v14 = crate::calc(37, v12, v13)?;
    let v15 = row[8];
    let v16 = crate::calc(37, v14, v15)?;
    let v17 = 0u64;
    let v18 = crate::calc(40, v16, v17)?;
    let v19 = 1u64;
    let v20 = crate::calc(45, v18, v19)?;
    let v21 = crate::calc(40, v16, v19)?;
    let v22 = crate::calc(40, v6, v19)?;
    let v23 = crate::calc(45, v22, v19)?;
    let v24 = 2u64;
    let v25 = crate::calc(32, v23, v24)?;
    let v26 = crate::calc(45, v21, v25)?;
    let v27 = crate::calc(32, v20, v26)?;
    Some([v27])
}
