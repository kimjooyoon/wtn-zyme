use super::*;

const BUDGET: usize = 65536;
const LIMIT: usize = 8192;
type Key = (u16, usize);
type Slot = Option<(Key, Box<[u8]>)>;

#[derive(Default)]
struct Set {
    ways: [Slot; 2],
    next: usize,
}

impl Set {
    fn find(&self, key: Key) -> Option<&[u8]> {
        self.ways
            .iter()
            .flatten()
            .find(|e| e.0 == key)
            .map(|e| &*e.1)
    }

    fn record(&mut self, key: Key, row: &[u8], free: &mut usize) {
        let slot = &mut self.ways[self.next];
        let available = *free + slot.as_ref().map_or(0, |e| e.1.len());
        if row.len() <= LIMIT.min(available) {
            *free = available - row.len();
            if let Some((prior, bytes)) = slot
                && bytes.len() == row.len()
            {
                bytes.copy_from_slice(row);
                *prior = key;
            } else {
                *slot = None;
                *slot = Some((key, row.into()));
            }
            self.next ^= 1;
        }
    }
}

fn lane((actor, at): Key) -> usize {
    let a = usize::from(actor);
    (a ^ (a >> 6) ^ (a >> 12) ^ at.wrapping_mul(37) ^ (at >> 6)) & 63
}

fn stream(
    view: &Held<'_>,
    ids: impl ExactSizeIterator<Item = Query>,
    mut out: impl Write,
    mut render: impl FnMut(Query, &mut Vec<u8>) -> R<()>,
) -> R<()> {
    let mut table: [Set; 64] = std::array::from_fn(|_| Set::default());
    let mut free = BUDGET;
    let mut buf = Vec::with_capacity(96);
    let n = ids.len();
    for (i, query) in ids.enumerate() {
        let key = view.coordinate(query);
        let set = &mut table[lane(key)];
        let bytes = if let Some(hit) = set.find(key) {
            hit
        } else {
            buf.clear();
            render(query, &mut buf).map_err(|(code, _)| (code, i))?;
            buf.push(b'\n');
            set.record(key, &buf, &mut free);
            &buf
        };
        out.write_all(bytes).map_err(|_| (11, i))?;
    }
    out.flush().map_err(|_| (11, n))
}

pub(in super::super) fn emit(
    doc: &projection::Projection,
    view: &Held<'_>,
    ids: impl ExactSizeIterator<Item = Query>,
    out: impl Write,
) -> R<()> {
    stream(view, ids, out, |query, buf| render(doc, view, query, buf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wtn_zyme::book::Book;

    #[test]
    fn each_coordinate_is_rendered_once_across_irregular_cursors() {
        let book = Book::<64, true>::default();
        let ids = (0..=u16::MAX).map(|i| ((i ^ (i >> 5)) & 63, Some(i)));
        let mut rendered = 0;
        let mut wire = Vec::new();
        stream(&book.holdings(), ids.clone(), &mut wire, |(who, _), row| {
            rendered += 1;
            row.push(who as u8);
            Ok(())
        })
        .unwrap();
        assert_eq!(rendered, 64);
        assert!(
            wire.into_iter()
                .eq(ids.flat_map(|(who, _)| [who as u8, b'\n']))
        );
    }

    #[test]
    fn replace_in_place_never_keeps_the_previous_key() {
        let mut set = Set::default();
        let mut free = 6;
        set.record((1, 1), b"abc", &mut free);
        set.record((2, 2), b"def", &mut free);
        let slot = set.find((1, 1)).unwrap().as_ptr();
        set.record((3, 3), b"ghi", &mut free);
        assert!(set.find((1, 1)).is_none());
        assert_eq!(set.find((3, 3)).unwrap().as_ptr(), slot);
        assert_eq!(set.find((3, 3)), Some(&b"ghi"[..]));
        assert_eq!(free, 0);
    }

    #[test]
    fn collisions_check_both_components_and_charge_only_retained_bytes() {
        let mut set = Set::default();
        let mut free = LIMIT + 2;
        set.record((0, 0), b"ab", &mut free);
        set.record((65, 0), &[4; LIMIT], &mut free);
        assert_eq!(free, 0);
        assert_eq!(lane((0, 0)), lane((65, 0)));
        assert_eq!(set.find((0, 0)), Some(&b"ab"[..]));
        assert_eq!(set.find((0, 1)), None);
        assert_eq!(set.find((1, 0)), None);
        set.record((0, 1), b"xyz", &mut free);
        assert_eq!(set.find((0, 1)), None);
        assert_eq!(free, 0);
        set.record((0, 1), b"x", &mut free);
        assert_eq!(set.find((0, 0)), None);
        assert_eq!(free, 1);
        set.record((65, 1), &[4; LIMIT + 1], &mut free);
        assert!(set.find((65, 0)).is_some());
        assert_eq!(free, 1);
    }
}
