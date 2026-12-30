mod commit_stage {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::{Command, Stdio};
    use wtn_zyme::book::effects::stage::serve;

    struct Flow {
        request: Value,
        quote: Value,
        grants: Value,
        select: Value,
        read: Value,
        recipe: Vec<u8>,
        ack: Value,
        body: Vec<u8>,
    }
    fn example() -> Value {
        let mut a = fresh();
        let page = all(&mut a, json!(["show", "wtn-zyme#commit_stage"]));
        assert_eq!(page[0][0], 2080);
        assert_eq!(page[1]["argv"], json!([64, 148]));
        assert_eq!(page[1]["authority"], json!([]));
        assert_eq!(page[3]["schema"], 2070);
        assert_eq!(page[4]["read"][0], 120);
        assert_eq!(page[5]["retry"], false);
        page[2]["example"].clone()
    }
    impl Flow {
        fn new(request: Value, allow: u8) -> Self {
            let mut a = fresh();
            let mut query = json!([64, 147, request[4], request[3], null]);
            let quote = a.request(&query).unwrap();
            let n = quote[4].as_array().unwrap().len();
            let grants = Value::Array(
                (0..n)
                    .rev()
                    .filter(|&i| allow & (1 << i) != 0)
                    .map(|i| effect_row(&query, &quote, i))
                    .collect(),
            );
            query[4] = grants.clone();
            let chosen = a.request(&query).unwrap();
            let op = chosen[2].as_u64().unwrap();
            let masks = chosen[4]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r[3].clone())
                .collect::<Vec<_>>();
            let mut req = request[4].clone();
            req[1] = json!(op);
            let recovery = a
                .request(&json!([64, 129, request[2], request[3], req, 262144]))
                .unwrap();
            let recipe = hex::decode(recovery[3][4].as_str().unwrap()).unwrap();
            let key = &recovery[2][2];
            let select = json!([64, 148, op, masks, key, recipe.len(), false]);
            let read = json!([120, key, recipe.len()]);
            let draft = a.prepare_commit(&req).unwrap();
            let head = draft.header();
            let tag = &head[1][3];
            assert_eq!(recovery[2][3][2][0][3], *tag);
            let body = draft
                .release(
                    &hex::decode(tag.as_str().unwrap())
                        .unwrap()
                        .try_into()
                        .unwrap(),
                    usize::MAX,
                )
                .unwrap();
            let ack = json!([
                op,
                tag,
                body.len(),
                key,
                hex::encode(Sha256::digest(&recipe))
            ]);
            for page in [&quote, &select] {
                assert!(page.to_string().len() <= 256);
            }
            Self {
                request,
                quote,
                grants,
                select,
                read,
                recipe,
                ack,
                body,
            }
        }
        fn input(&self) -> String {
            format!(
                "{}\n{}\n{}\n{}\n",
                self.request, self.grants, self.read, self.ack
            )
        }
        fn front(&self) -> Vec<u8> {
            format!("{}\n{}\n", self.quote, self.select).into_bytes()
        }
        fn acked(&self) -> Vec<u8> {
            [self.front().as_slice(), &self.recipe].concat()
        }
        fn result(&self) -> Vec<u8> {
            [self.acked().as_slice(), &self.body].concat()
        }
    }

    fn run(s: &str, width: usize, ok: bool) -> Vec<u8> {
        let mut out = vec![];
        let status = serve(BufReader::with_capacity(width, s.as_bytes()), &mut out);
        assert_eq!(status.is_ok(), ok, "{status:?}");
        out
    }

    #[test]
    fn selection_reuses_original_statement_and_exact_recovery_bytes() {
        let mut r = example();
        r[2] = json!(419);
        let cases = [
            json!([[0, 1, 0, 1024]]),
            json!([[0, 32768, 1, 1024]]),
            json!([[32768, 32768, -1, 1024]]),
            json!([[7, 3], [3, 5], [7, 3], [1, 9]]),
            json!([[65535, 1, -65535, 2]]),
            json!([[0, 1], [1, 2]].repeat(512)),
        ];
        for spec in cases {
            r[4][6] = spec;
            for allowed in [1, 2, 3] {
                let f = Flow::new(r.clone(), allowed);
                assert_eq!(f.select[2], if allowed == 1 { 128 } else { 131 });
                for chunk in [1, 7, 16384] {
                    assert_eq!(run(&f.input(), chunk, true), f.result());
                }
            }
        }
    }

    #[test]
    fn missing_or_mixed_grants_never_release_a_frame() {
        let f = Flow::new(example(), 3);
        let pre = format!("{}\n", f.request);
        let q = format!("{}\n", f.quote);
        for mut row in [f.grants[0].clone(), f.grants[1].clone()] {
            for i in 1..=3 {
                let orig = row[i].take();
                row[i] = json!("ff".repeat(32));
                let mut masks = [2048; 2];
                masks[usize::from(row[0] == 131)] = 1 << (i - 1);
                let denied = json!([64, 148, null, masks, null, 0, false]);
                let input = format!("{pre}[{row}]\n");
                let expected = format!("{q}{denied}\n");
                assert_eq!(run(&input, 4, true), expected.as_bytes());
                assert_eq!(
                    run(&format!("{input}{}\n", f.ack), 4, false),
                    expected.as_bytes()
                );
                row[i] = orig;
            }
        }
        for s in [
            "".to_owned(),
            "null\n".to_owned(),
            format!("[{0},{0}]\n", f.grants[0]),
            format!("{}[]\n", " ".repeat(769)),
        ] {
            assert_eq!(run(&format!("{pre}{s}"), 9, false), q.as_bytes());
        }
        let mut bad = f.request.clone();
        for (index, v) in [
            (0, json!(65)),
            (1, json!(147)),
            (2, json!(u64::MAX)),
            (2, json!(67108864)),
            (3, json!("ee".repeat(32))),
        ] {
            bad[index] = v;
            assert!(run(&format!("{bad}\n"), 1, false).is_empty());
            bad[index] = f.request[index].clone();
        }
    }

    #[test]
    fn exact_grant_flush_and_total_consumption_before_release() {
        let f = Flow::new(example(), 3);
        let prefix = format!("{}\n{}\n", f.request, f.grants);
        let ack_at = format!("{prefix}{}\n", f.read);
        for (row, prior, expected) in [(&f.read, &prefix, f.front()), (&f.ack, &ack_at, f.acked())]
        {
            for i in 0..row.as_array().unwrap().len() {
                let mut bad = row.clone();
                bad[i] = match i {
                    0 => json!(128),
                    2 => json!(row[i].as_u64().unwrap() - 1),
                    _ => json!("33".repeat(32)),
                };
                let tail = if prior == &prefix {
                    format!("{}\n", f.ack)
                } else {
                    String::new()
                };
                assert_eq!(run(&format!("{prior}{bad}\n{tail}"), 2, false), expected);
            }
            for v in [
                "".to_owned(),
                "[]\n".to_owned(),
                row.to_string(),
                format!("{}{row}\n", " ".repeat(257)),
            ] {
                assert_eq!(run(&format!("{prior}{v}"), 3, false), expected);
            }
        }
        for suffix in ["\n", " ", "[]", "x", "\0"] {
            assert_eq!(run(&format!("{}{suffix}", f.input()), 2, false), f.acked());
        }
        let mut next = f.request.clone();
        next[2] = json!(101);
        let other = Flow::new(next, 3);
        assert_eq!(other.body, f.body);
        assert_ne!(other.select[4], f.select[4]);
        assert_eq!(
            run(&format!("{ack_at}{}\n", other.ack), 8, false),
            f.acked()
        );
    }

    #[test]
    fn failed_flush_and_truncation_never_advance_to_the_next_stage() {
        struct Sink {
            bytes: Vec<u8>,
            budget: usize,
            fail: usize,
            flushes: usize,
        }
        impl Write for Sink {
            fn write(&mut self, input: &[u8]) -> std::io::Result<usize> {
                let n = input.len().min(self.budget);
                self.bytes.extend_from_slice(&input[..n]);
                self.budget -= n;
                Ok(n)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.flushes += 1;
                if self.flushes == self.fail {
                    Err(std::io::ErrorKind::BrokenPipe.into())
                } else {
                    Ok(())
                }
            }
        }
        let f = Flow::new(example(), 3);
        let expected = f.result();
        let wire = f.input();
        let stops = [
            f.quote.to_string().len() + 1,
            f.front().len(),
            f.acked().len(),
            expected.len(),
        ];
        for (i, n) in stops.into_iter().enumerate() {
            for (budget, fail, count) in [(n, i + 1, n), (n - 1, 0, n - 1)] {
                let mut writer = Sink {
                    bytes: vec![],
                    budget,
                    fail,
                    flushes: 0,
                };
                assert!(serve(wire.as_bytes(), &mut writer).is_err());
                assert_eq!(writer.bytes, expected[..count]);
                assert_eq!(writer.flushes, i + usize::from(fail != 0));
            }
        }
        for (n, _) in wire.match_indices('\n') {
            let got = run(&wire[..n], 1, false);
            assert!(f.acked().starts_with(&got));
        }
    }

    #[test]
    fn bounded_selection_at_last_possible_cut_has_no_extra_write_bytes() {
        let mut q = example();
        q[4][6] = json!([[0, 1], [1, 2]].repeat(512));
        q[2] = json!((64u64 << 20) - 17);
        let f = Flow::new(q.clone(), 3);
        let legacy = |grants: &Value| json!([64, 147, q[4], q[3], grants]).to_string().len() + 1;
        let mut selected = q[4].clone();
        selected[1] = f.select[2].clone();
        let before = legacy(&Value::Null)
            + legacy(&f.grants)
            + json!([64, 129, q[2], q[3], selected, 262144])
                .to_string()
                .len()
            + 1
            + selected.to_string().len();
        assert!(3 * f.input().len() < before);
        assert_eq!(run(&f.input(), 13, true), f.result());
        q[2] = json!((64u64 << 20) - 16);
        assert!(run(&format!("{q}\n"), 13, false).is_empty());
    }

    #[test]
    fn compiler_flushes_to_a_host_that_never_repeats_source() {
        let f = Flow::new(example(), 3);
        let mut c = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .args(["64", "148"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut tx = c.stdin.take().unwrap();
        let mut rx = BufReader::new(c.stdout.take().unwrap());
        for (q, v) in [(&f.request, &f.quote), (&f.grants, &f.select)] {
            writeln!(tx, "{q}").unwrap();
            let mut s = String::new();
            rx.read_line(&mut s).unwrap();
            assert_eq!(s, format!("{v}\n"));
        }
        writeln!(tx, "{}", f.read).unwrap();
        let mut saved = vec![0; f.recipe.len()];
        rx.read_exact(&mut saved).unwrap();
        assert_eq!(saved, f.recipe);
        writeln!(tx, "{}", f.ack).unwrap();
        drop(tx);
        let mut frame = vec![];
        rx.read_to_end(&mut frame).unwrap();
        assert!(c.wait().unwrap().success());
        assert_eq!(frame, f.body);
    }
}
