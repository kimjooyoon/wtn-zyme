use super::{HEAD, Plan, R, Span, WIDTH, render};

const HITS: usize = 32;

impl Plan<'_> {
    pub fn render_snapshot<'a>(
        &self,
        day: u64,
        population_bound: impl FnOnce() -> Option<u64>,
        read: impl FnMut(u16) -> Option<&'a str>,
    ) -> R<Vec<u8>> {
        if self.visits >= 128
            && let [row] = self.frame[HEAD..].as_chunks::<WIDTH>().0
            && let Some(total) = population_bound().filter(|&t| t <= HITS as u64)
        {
            return self.sparse(Span::read(row), total as usize, day, read);
        }
        self.render(day, read)
    }

    fn sparse<'a>(
        &self,
        span: Span,
        total: usize,
        day: u64,
        mut read: impl FnMut(u16) -> Option<&'a str>,
    ) -> R<Vec<u8>> {
        let mut hits = [(0u16, ""); HITS];
        let mut used = 0;
        let desc = span.step < 0;
        for i in 0..span.len {
            if used == total {
                break;
            }
            let rank = if desc { span.len - 1 - i } else { i };
            if let Some(word) = read(span.id(rank)) {
                hits[used] = (rank, word);
                used += 1;
            }
        }
        let hits = &mut hits[..used];
        if desc {
            hits.reverse();
        }
        let mut slot = 0;
        let mut cursor = 0;
        let weight = usize::from(span.weight);
        let segments = std::iter::from_fn(|| {
            if cursor == span.len {
                return None;
            }
            let next = hits.get(slot).map_or(span.len, |&(rank, _)| rank);
            if cursor < next {
                let gap = next - cursor;
                cursor = next;
                return Some((used as u16, usize::from(gap) * weight));
            }
            let key = slot as u16;
            slot += 1;
            cursor += 1;
            Some((key, weight))
        });
        render::emit(self.frame[2], self.shape(), segments, day, |key| {
            hits.get(usize::from(key)).map(|&(_, label)| label)
        })
    }
}
