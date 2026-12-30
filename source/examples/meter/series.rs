use super::fixture::{BASE, EDIT, WIDTH};
use std::{
    ffi::{OsStr, OsString},
    path::Path,
};
use wtn_zyme::book::fused::history::join;

pub(super) fn digest(value: &std::ffi::OsStr) -> bool {
    value.to_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

pub(super) fn within(arg: &std::ffi::OsStr, max: u64) -> bool {
    arg.to_str()
        .is_some_and(|s| s.parse::<u64>().is_ok_and(|v| (1..=max).contains(&v)))
}

fn number(s: &OsStr) -> Option<usize> {
    let text = s.to_str()?;
    text.parse::<usize>().ok().filter(|n| n.to_string() == text)
}

fn valid(
    n: usize,
    key: &OsStr,
    head: &OsStr,
    size: &OsStr,
    answer: &OsStr,
    positions: &OsStr,
) -> bool {
    digest(key)
        && digest(head)
        && number(size) == Some(BASE.len() + EDIT.len() * n)
        && number(answer).is_some_and(|k| (1..=4194304).contains(&k))
        && number(positions) == Some(9 * WIDTH * n)
}

fn chain(rest: &[OsString]) -> bool {
    let [
        count,
        key,
        head,
        size,
        answer,
        verbs,
        rows,
        mask,
        lo,
        hi,
        positions,
    ] = rest
    else {
        return false;
    };
    let Ok(n) = join::count(count.to_str().unwrap_or("")) else {
        return false;
    };
    verbs == "131074"
        && number(rows) == Some(2 * n)
        && mask == "9"
        && lo == "0"
        && hi == "8"
        && valid(n, key, head, size, answer, positions)
}

pub(super) fn allowed(bin: &OsStr, root: &Path, args: &[OsString]) -> bool {
    if Path::new(bin).file_name() != Some(OsStr::new("wtn-zyme-bridge")) {
        return false;
    }
    match args {
        [
            op,
            start,
            kind,
            rev,
            seal,
            anchor,
            verbs,
            rows,
            bytes,
            mask,
            lo,
            hi,
            positions,
            cap,
        ] if op == "151" => {
            number(start)
                .and_then(|v| v.checked_sub(BASE.len()))
                .is_some_and(|v| v.is_multiple_of(EDIT.len()) && v / EDIT.len() < 1024)
                && kind == "131"
                && digest(rev)
                && digest(seal)
                && digest(anchor)
                && verbs == "131074"
                && rows == "2"
                && number(bytes) == Some(EDIT.len())
                && mask == "1"
                && lo == "0"
                && hi == "8"
                && number(positions) == Some(9 * WIDTH)
                && number(cap) == Some(384 * WIDTH)
        }
        [op, rest @ ..] if op == "152" => chain(rest),
        [
            op,
            dir,
            count,
            pin,
            token,
            from,
            limit,
            key,
            head,
            size,
            answer,
            mask,
            lo,
            hi,
            positions,
        ] if op == "153" => {
            let Ok(n) = join::count(count.to_str().unwrap_or("")) else {
                return false;
            };
            dir == root.as_os_str()
                && digest(pin)
                && digest(token)
                && valid(n, key, head, size, answer, positions)
                && number(from)
                    .zip(number(answer))
                    .is_some_and(|(at, len)| at < len)
                && number(limit).is_some_and(|l| (1..=4194304).contains(&l))
                && mask == "25"
                && lo == "0"
                && hi == "8"
        }
        [op, dir, tag, delta, rest @ ..] if op == "154" => {
            dir == root.as_os_str() && digest(tag) && digest(delta) && chain(rest)
        }
        _ => false,
    }
}

#[test]
fn only_exact_bounded_series_shapes_are_measurable() {
    let bin = OsStr::new("/bin/wtn-zyme-bridge");
    let root = Path::new("/session");
    let pin = "0a".repeat(32);
    let base = BASE.len().to_string();
    let edit = EDIT.len().to_string();
    let size = (BASE.len() + EDIT.len()).to_string();
    let chain = [
        "1", &pin, &pin, &size, "120", "131074", "2", "9", "0", "8", "432",
    ];
    let runs = [
        vec![
            "151", &base, "131", &pin, &pin, &pin, "131074", "2", &edit, "1", "0", "8", "432",
            "18432",
        ],
        [&["152"][..], &chain].concat(),
        vec![
            "153", "/session", "1", &pin, &pin, "119", "256", &pin, &pin, &size, "120", "25", "0",
            "8", "432",
        ],
        [&["154", "/session", &pin, &pin][..], &chain].concat(),
    ];
    for words in runs {
        let mut args: Vec<_> = words.iter().map(OsString::from).collect();
        assert!(allowed(bin, root, &args), "{words:?}");
        assert!(!allowed(OsStr::new("/bin/wtn"), root, &args));
        assert!(!allowed(bin, root, &args[1..]));
        for i in 0..args.len() {
            let keep = args[i].clone();
            for bad in [
                "",
                "+1",
                "01",
                "18446744073709551616",
                "malformed",
                "/other",
                &"AA".repeat(32),
            ] {
                args[i] = bad.into();
                assert!(!allowed(bin, root, &args), "{words:?} {i} {bad}");
            }
            args[i] = keep;
        }
        args.push("0".into());
        assert!(!allowed(bin, root, &args));
    }
    let mut args = [
        "153", "/session", "1", &pin, &pin, "120", "1", &pin, &pin, &size, "120", "25", "0", "8",
        "432",
    ]
    .map(OsString::from);
    assert!(!allowed(bin, root, &args));
    args[5] = "0".into();
    for (i, x) in [
        (2, "1025"),
        (6, "0"),
        (6, "4194305"),
        (9, "46"),
        (10, "4194305"),
        (11, "26"),
        (14, "433"),
    ] {
        let mut bad = args.clone();
        bad[i] = x.into();
        assert!(!allowed(bin, root, &bad));
    }
}
