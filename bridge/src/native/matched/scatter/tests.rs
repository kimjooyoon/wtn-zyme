use super::*;
use lines::Text;
use wtn_zyme::book::scatter::{encode, seal};

fn plan(q: &[Query]) -> Vec<u8> {
    encode(&[0; 32], q.iter().copied().map(Ok)).unwrap()
}

#[test]
fn last_distinct_read_denied_before_any_file_or_output() {
    let q = plan(&[(1, None), (1, None), (1, None), (2, Some(65535))]);
    let scope = Scope::read_range(&["1".into(), "1".into()]).unwrap();
    let mut out = Vec::new();
    assert_eq!(
        Host::scatter(Path::new(""), scope, seal(&q), q.as_slice(), &mut out),
        Err((18, 3))
    );
    assert!(out.is_empty());
    let scope = Scope::read_range(&[]).unwrap();
    assert!(checked(&scope, &[4; 32], &q).is_err());
    let mut bad = q;
    *bad.last_mut().unwrap() = 255;
    assert!(checked(&scope, &seal(&bad), &bad).is_err());
}

#[test]
fn overflow_restarts_from_zero_without_releasing_a_cached_prefix() {
    let mut doc = projection::Projection::new(Text::Memory(String::new()));
    let mut add = |s: &str| doc.add(0, s).unwrap();
    add("deposit a0 999999");
    for i in 0..120 {
        add(&format!("offer c{i} a0 2"));
    }
    let source = Source::Projected(&doc);
    let q = (0..28)
        .map(|i| (0, Some(i * 2)))
        .cycle()
        .take(61)
        .collect::<Vec<_>>();
    let wire = plan(&q);
    let map = Map::open(&wire, &seal(&wire)).unwrap();
    let mut cache = Cache::default();
    assert!(source.render(map.keys(), false, &mut cache).is_err());
    assert!(cache.full);
    assert!(cache.payload.capacity() <= MAX_CACHE && !cache.ends.is_empty());
    let mut actual = Vec::new();
    source.emit(&map, &mut actual).unwrap();
    let mut expected = Vec::new();
    source.render(q.into_iter(), false, &mut expected).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn cached_rows_preserve_interrupted_output_offsets() {
    let q = plan(&[(1, None), (1, None), (2, None), (1, None)]);
    let map = Map::open(&q, &seal(&q)).unwrap();
    let mut cache = Cache::default();
    cache.write_all(b"a\n").unwrap();
    assert_eq!(cache.emit(&map, std::io::sink()), Err((31, 0)));
    cache.write_all(b"b\n").unwrap();
    let mut bytes = [0; 5];
    assert_eq!(cache.emit(&map, bytes.as_mut_slice()), Err((11, 2)));
    assert_eq!(bytes, b"a\na\nb"[..]);
    let mut all = Vec::new();
    cache.emit(&map, &mut all).unwrap();
    assert_eq!(all, b"a\na\nb\na\n");
}
