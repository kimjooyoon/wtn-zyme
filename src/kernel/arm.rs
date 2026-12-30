use super::{Block, LANES, R};
use std::arch::aarch64::*;

#[inline]
#[target_feature(enable = "neon")]
fn any(mask: uint64x2_t) -> bool {
    vgetq_lane_u64::<0>(mask) | vgetq_lane_u64::<1>(mask) != 0
}

#[inline]
pub(super) fn checked<const ADD: bool>(x: &Block, y: &Block, out: &mut Block) -> bool {
    unsafe { checked_inner::<ADD>(x, y, out) }
}

#[inline]
#[target_feature(enable = "neon")]
fn checked_inner<const ADD: bool>(x: &Block, y: &Block, out: &mut Block) -> bool {
    let mut flags = [vdupq_n_u64(0); 4];
    for ((a, b), d) in
        x.0.as_chunks::<8>()
            .0
            .iter()
            .zip(y.0.as_chunks::<8>().0)
            .zip(out.0.as_chunks_mut::<8>().0)
    {
        for (j, flag) in flags.iter_mut().enumerate() {
            let (xa, xb) = unsafe {
                (
                    vld1q_u64(a.as_ptr().add(2 * j)),
                    vld1q_u64(b.as_ptr().add(2 * j)),
                )
            };
            let z = if ADD {
                vaddq_u64(xa, xb)
            } else {
                vsubq_u64(xa, xb)
            };
            let bad = if ADD {
                vcltq_u64(z, xa)
            } else {
                vcltq_u64(xa, xb)
            };
            *flag = vorrq_u64(*flag, bad);
            unsafe { vst1q_u64(d.as_mut_ptr().add(2 * j), z) };
        }
    }
    !any(vorrq_u64(
        vorrq_u64(flags[0], flags[1]),
        vorrq_u64(flags[2], flags[3]),
    ))
}

#[inline]
pub(super) fn add_constant(inputs: &[u64], outputs: &mut [u64], bias: u64) -> R<()> {
    unsafe { add_inner(inputs, outputs, bias) }
}

#[inline]
#[target_feature(enable = "neon")]
fn add_inner(inputs: &[u64], outputs: &mut [u64], bias: u64) -> R<()> {
    let v = vdupq_n_u64(bias);
    let mut done = 0;
    for (x, out) in inputs
        .as_chunks::<8>()
        .0
        .iter()
        .zip(outputs.as_chunks_mut::<8>().0)
    {
        let uint64x2x4_t(a, b, c, d) = unsafe { vld1q_u64_x4(x.as_ptr()) };
        let (p, q, r, s) = (
            vaddq_u64(a, v),
            vaddq_u64(b, v),
            vaddq_u64(c, v),
            vaddq_u64(d, v),
        );
        let lo = vorrq_u64(vcltq_u64(p, a), vcltq_u64(q, b));
        let hi = vorrq_u64(vcltq_u64(r, c), vcltq_u64(s, d));
        if any(vorrq_u64(lo, hi)) {
            break;
        }
        unsafe { vst1q_u64_x4(out.as_mut_ptr(), uint64x2x4_t(p, q, r, s)) }
        done += 8;
    }
    for (j, (&x, out)) in inputs[done..].iter().zip(&mut outputs[done..]).enumerate() {
        *out = x.checked_add(bias).ok_or((7, done + j))?;
    }
    Ok(())
}

#[inline]
pub(super) fn gather<const WIDTH: usize>(
    inputs: &[u64],
    blocks: &mut [Block],
    params: &[(u16, u8)],
) {
    let (rows, tail) = inputs.as_chunks::<WIDTH>();
    debug_assert!(tail.is_empty());
    let rows: &[[u64; WIDTH]; LANES] = rows.try_into().unwrap();
    for &(dst, slot) in params {
        let col = &mut blocks[dst as usize].0;
        let slot = slot as usize;
        assert!(slot < WIDTH);
        for (out, row) in col.iter_mut().zip(rows) {
            *out = row[slot];
        }
    }
}

#[inline]
pub(super) fn split(inputs: &[u64], blocks: &mut [Block], x: usize, y: usize) {
    let [x, y] = blocks.get_disjoint_mut([x, y]).unwrap();
    for ((src, a), b) in inputs
        .as_chunks::<4>()
        .0
        .iter()
        .zip(x.0.as_chunks_mut::<2>().0)
        .zip(y.0.as_chunks_mut::<2>().0)
    {
        let uint64x2x2_t(l, r) = unsafe { vld2q_u64(src.as_ptr()) };
        unsafe {
            vst1q_u64(a.as_mut_ptr(), l);
            vst1q_u64(b.as_mut_ptr(), r);
        }
    }
}

#[inline]
pub(super) fn merge(x: &Block, y: &Block, outputs: &mut [u64]) {
    debug_assert_eq!(outputs.len(), 2 * LANES);
    for ((out, a), b) in outputs
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(x.0.as_chunks::<2>().0)
        .zip(y.0.as_chunks::<2>().0)
    {
        unsafe {
            vst2q_u64(
                out.as_mut_ptr(),
                uint64x2x2_t(vld1q_u64(a.as_ptr()), vld1q_u64(b.as_ptr())),
            );
        }
    }
}
