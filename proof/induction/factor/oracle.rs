use serde_json::{Value, json, to_vec};

pub(super) fn rust(src: &Value, args: &Value) -> Option<Value> {
    factor(src, args)
}

include!(env!("ZYME_FACTOR_BODY"));

pub(super) const LABELS: [&[u8]; 8] = [
    b"day\n",
    b"season\n",
    b"withdraw alpha 21\n",
    b"withdraw alpha 21\n",
    b"",
    b"",
    b"grant alpha 21\n",
    b"deposit alpha 21\n",
];

pub(super) fn tokens() -> [Value; 8] {
    [
        json!([5, 17, []]),
        json!([5, 18, []]),
        json!([5, 3, [0, 1]]),
        json!([5, 3, [0, 3]]),
        json!([1, 1]),
        json!([1, 0]),
        json!([5, 0, [0, 1]]),
        json!([5, 1, [0, 3]]),
    ]
}

pub(super) fn event(x: u8) -> bool {
    !matches!(x, 4 | 5)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Cut {
    pub suffix: usize,
    pub saved: usize,
    pub width: usize,
    pub first: usize,
    pub extra: usize,
    pub shape: usize,
}

impl Cut {
    pub fn fields(self) -> [usize; 6] {
        [
            self.suffix,
            self.saved,
            self.width,
            self.first,
            self.extra,
            self.shape,
        ]
    }
}

pub(super) fn brute(version: u8, rows: &[u8]) -> Cut {
    let suffix = rows.iter().rev().take_while(|&&x| event(x)).count();
    let mut best = Cut {
        suffix,
        ..Cut::default()
    };
    if version != 2 {
        return best;
    }
    for width in 1..=suffix / 2 {
        let mut pos = rows.len() - width;
        let unit = &rows[pos..];
        while pos >= rows.len() - suffix + width && rows[pos - width..pos] == *unit {
            pos -= width;
        }
        let saved = rows.len() - pos - width;
        if saved > best.saved {
            let first = rows[..pos].iter().filter(|&&x| event(x)).count();
            best = Cut {
                suffix,
                saved,
                width,
                first,
                extra: saved / width,
                shape: if first == 0 { 2 } else { 4 },
            };
        }
    }
    best
}

pub(super) fn check(src: &Value, args: &Value, rows: &[u8], cut: Cut, actual: &Option<Value>) {
    if cut.saved == 0 {
        assert!(actual.is_none(), "{rows:?} {cut:?}");
        return;
    }
    let g = actual.as_ref().unwrap().as_array().unwrap();
    assert_eq!(g.len(), cut.shape, "{rows:?}");
    assert_eq!(g[0].as_array().unwrap().len(), 3);
    assert_eq!(g[0][0], 0);
    assert_eq!(g[0][1].as_array().unwrap().len(), 2);
    assert_eq!(g[0][1][0], 2);
    assert_eq!(g[0][2], *args);
    let source = src[1].as_array().unwrap();
    let once = g[0][1][1].as_array().unwrap();
    let kept = source.len() - cut.saved;
    assert_eq!(once, &source[..kept]);
    let unit = &once[kept - cut.width..];
    assert!(unit.iter().all(|row| row[0] == 5));
    for extra in source[kept..].chunks(cut.width) {
        assert_eq!(extra, unit);
    }
    if cut.first == 0 {
        assert_eq!(g[1], json!([2, 0, cut.extra + 1]));
    } else {
        assert_eq!(g[1], json!([3, 0, cut.first, cut.width]));
        assert_eq!(g[2], json!([2, 1, cut.extra]));
        assert_eq!(g[3], json!([1, 0, 2]));
    }
}

pub(super) fn reassemble(src: &Value, g: &Value, cut: Cut) {
    let leaf = &g[0][1];
    let body = leaf[1].as_array().unwrap();
    let mut head = to_vec(leaf).unwrap();
    assert!(head.ends_with(b"]]"));
    head.truncate(head.len() - 2);
    let mut tail = to_vec(&body[body.len() - cut.width..]).unwrap();
    assert_eq!(tail.pop(), Some(b']'));
    assert_eq!(tail[0], b'[');
    tail[0] = b',';
    for _ in 0..cut.extra {
        head.extend_from_slice(&tail);
    }
    head.extend_from_slice(b"]]");
    assert_eq!(head, to_vec(src).unwrap());
}
