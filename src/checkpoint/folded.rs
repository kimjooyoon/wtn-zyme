#[rustfmt::skip]
const _: () = assert!(matches!(super::ADVANCE, [10, 0, 129, 35, 10, 2, 10, 0, 43, 129, 40, 41, 10, 3, 10, 1, 43, 129, 40, 41, 129, 45, 48]));

#[inline]
pub fn advance(row: &[u64; 4]) -> u64 {
    let u0 = (1u64 < row[2]) as u64;
    let u1 = (0u64 < row[3]) as u64;
    let u2 = row[2].wrapping_sub(row[0]);
    let u3 = row[3].wrapping_sub(row[1]);
    let u4 = (u2 == 1u64) as u64;
    let u5 = (u3 == 1u64) as u64;
    let u6 = u0 & u1;
    let u7 = u6 & u4;
    u7 & u5
}

#[rustfmt::skip]
const _: () = assert!(matches!(super::OBSERVE, [1, 211, 254, 255, 255, 255, 255, 255, 255, 10, 0, 35, 10, 1, 10, 0, 35, 41, 10, 3, 10, 1, 35, 41, 10, 2, 10, 3, 43, 129, 35, 41, 1, 44, 1, 0, 0, 0, 0, 0, 0, 10, 2, 10, 0, 43, 35, 41, 10, 2, 10, 0, 43, 10, 4, 43, 129, 35, 41, 129, 45, 10, 0, 1, 212, 254, 255, 255, 255, 255, 255, 255, 35, 130, 45, 32, 48]));

#[inline]
pub fn observe(row: &[u64; 5]) -> u64 {
    let u0 = row[1].wrapping_sub(row[0]);
    let u1 = row[2].wrapping_sub(row[0]);
    let u2 = row[3].wrapping_sub(row[0]);
    let u3 = (u0 <= u2) as u64;
    let u4 = (u2 < u1) as u64;
    let u5 = (u1 <= 300u64) as u64;
    let u6 = (row[4] < u1) as u64;
    let u7 = u3 & u4;
    let u8 = u7 & u5;
    let u9 = u8 & u6;
    let u10 = (18446744073709551315u64 < row[0]) as u64;
    if u10 == 1 { 2u64 } else { u9 }
}

#[rustfmt::skip]
const _: () = assert!(matches!(crate::floor::COMPARE, [130, 10, 0, 35, 129, 10, 1, 10, 2, 37, 10, 3, 37, 10, 4, 37, 10, 5, 37, 35, 41, 10, 0, 128, 40, 133, 10, 1, 129, 40, 131, 45, 43, 45, 10, 0, 129, 40, 129, 10, 1, 129, 40, 130, 10, 2, 129, 40, 131, 45, 32, 45, 32, 45, 32, 10, 0, 130, 40, 129, 10, 1, 129, 40, 131, 10, 3, 129, 40, 10, 4, 129, 40, 41, 10, 5, 129, 40, 41, 10, 6, 129, 35, 41, 10, 8, 10, 6, 43, 129, 40, 41, 10, 9, 10, 7, 43, 129, 40, 41, 131, 45, 32, 45, 32, 45, 32, 45, 48]));

#[inline]
pub fn compare(row: &[u64; 10]) -> u64 {
    let u0 = row[1] | row[2];
    let u1 = u0 | row[3];
    let u2 = u1 | row[4];
    let u3 = u2 | row[5];
    let u4 = (u3 <= 1u64) as u64;
    let u5 = (row[0] <= 2u64) as u64;
    let u6 = u4 & u5;
    let u7 = (1u64 < row[8]) as u64;
    let u8 = (0u64 < row[9]) as u64;
    let u9 = row[8].wrapping_sub(row[6]);
    let u10 = row[9].wrapping_sub(row[7]);
    let u11 = (u9 == 1u64) as u64;
    let u12 = (u10 == 1u64) as u64;
    let u13 = u7 & u8;
    let u14 = u13 & u11;
    let u15 = u14 & u12;
    let u16 = row[3] & row[4];
    let u17 = u16 & row[5];
    let u18 = u17 & u15;
    let u19 = (row[0] == 1u64) as u64;
    let u20 = if u19 == 1 { row[2] } else { u18 };
    let u21 = row[0] | (row[1] << 2);
    let u22 = u21 | (u20 << 3);
    let u23 = 531988895759466773u64.wrapping_shr((u22 << 2) as u32) & 15;
    if u6 == 1 { u23 } else { 0u64 }
}
