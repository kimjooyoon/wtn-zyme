use super::{
    R, Read, Sweep,
    render::{LABELS, Labels},
};

const _: () = assert!(LABELS <= 16);

impl Sweep {
    pub fn snapshot(
        &self,
        day: u64,
        mut phase: impl FnMut(u16) -> Option<&'static str>,
    ) -> R<Vec<u8>> {
        let width = usize::from(self.width);
        let mut extended = false;
        let result = if !self.reads().any(|r| matches!(r, Read::Shift(..))) {
            self.window::<0>(day, &mut phase, &mut extended)
        } else if width <= 4096 {
            self.window::<2048>(day, &mut phase, &mut extended)
        } else {
            self.window::<16384>(day, &mut phase, &mut extended)
        };
        if extended {
            self.render(day, phase)
        } else {
            result
        }
    }

    #[inline(never)]
    fn window<const N: usize>(
        &self,
        day: u64,
        phase: &mut impl FnMut(u16) -> Option<&'static str>,
        extended: &mut bool,
    ) -> R<Vec<u8>> {
        let mut table = Labels::default();
        let mut order = (0, [0; LABELS]);
        let mut cache = [0u8; N];
        let mask = N.saturating_sub(1);
        self.collect(|op, out| {
            let incoming = match op {
                Read::Full(row) => {
                    table = Labels::default();
                    order.0 = 0;
                    row
                }
                Read::Shift(leave, enter) => {
                    for id in leave.0..leave.0 + leave.1 {
                        let packed = cache[(id >> 1) & mask];
                        let index = (packed >> ((id & 1) * 4)) & 15;
                        table.subtract(usize::from(index))?;
                    }
                    enter
                }
            };
            for id in incoming.0..incoming.0 + incoming.1 {
                let state = phase(id as u16).filter(|s| *s != "missing");
                let Ok(code) = table.push(state, 1) else {
                    *extended = true;
                    return Err((31, id));
                };
                if N != 0 {
                    let slot = &mut cache[(id >> 1) & mask];
                    let shift = (id & 1) * 4;
                    *slot = (*slot & !(15 << shift)) | ((code - b'A') << shift);
                }
            }
            table.ordered(out, day, &mut order)
        })
    }
}
