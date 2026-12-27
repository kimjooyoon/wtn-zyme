mod octets {
    use super::*;
    use sha2::{Digest, Sha256};

    const MCP: [&str; 2] = ["2025-11-25", "2026-07-28"];
    const TOOLS: [&str; 3] = ["read", "reads", "claims"];

    fn key(id: &str) -> Value {
        json!(["a".repeat(64), id, 100])
    }

    fn identity(bytes: &[u8]) -> Value {
        json!([bytes.len(), hex::encode(Sha256::digest(bytes))])
    }

    fn original(bytes: &[u8]) -> Value {
        match std::str::from_utf8(bytes) {
            Ok(s) => json!(["original", s]),
            Err(_) => json!(["original",{"hex":hex::encode(bytes)}]),
        }
    }

    fn request(agent: &mut Agent, name: &str, args: Value) -> Value {
        let frame = json!([63, ["run", name, args], 4096]);
        agent.request(&frame).unwrap()[1].take()
    }

    fn run(name: &str, args: Value) -> Value {
        let mut agent = fresh();
        let mut out = request(&mut agent, name, args);
        assert!(out.get("fault").is_none(), "{name} {out}");
        let mut view = if out["next"].is_null() {
            out["data"][0].take()
        } else {
            let mut s = String::new();
            while !out["next"].is_null() {
                let mut q = out["next"].take();
                assert_eq!(q["at"], s.len());
                q["remaining"] = json!(65536);
                q["tokens"] = json!(4096);
                out = agent.tool(&q);
                s.push_str(out["part"].as_str().unwrap());
                assert!(s.len() <= 65536);
            }
            serde_json::from_str(&s).unwrap()
        };
        assert_eq!(view["authority"], "none");
        assert_eq!(view["dispatch"], false);
        view["preview"].take()
    }

    fn bad(name: &str, args: Value) {
        let r = request(&mut fresh(), name, args);
        assert_eq!(r["fault"], "shape", "{name} {r}");
        assert!(r.get("data").is_none());
    }

    #[test]
    fn ten_pure_tasks_have_exact_schemas_and_reject_missing_arguments() {
        let mut agent = fresh();
        let ops = "mode bind decode compare review changes assemble denials claims route";
        for (n, op) in ops.split_ascii_whitespace().enumerate() {
            let id = 800 + n;
            let name = format!("body_{op}");
            let item = all(&mut agent, json!(["show", id]));
            assert_eq!(item[1]["args"][1], name);
            assert_eq!(item[1]["dispatch"], false);
            assert_eq!(all(&mut agent, json!(["search", name]))[0][0], id);
            bad(&name, json!([]));
        }
    }

    #[test]
    fn exact_mode_depends_on_peer_support_not_protocol_date() {
        for mcp in MCP {
            for method in TOOLS {
                let r = run("body_mode", json!([[mcp, true], method, "body"]));
                let mut flags = json!({"original":true});
                if method == "claims" {
                    flags["include_text"] = true.into();
                }
                assert_eq!(r["arguments"], flags);
                if mcp == MCP[0] {
                    assert_eq!(r["initialize"]["protocolVersion"], mcp);
                    assert!(r.get("_meta").is_none());
                } else {
                    assert_eq!(r["_meta"]["io.modelcontextprotocol/protocolVersion"], mcp);
                    assert!(r["_meta"]["io.modelcontextprotocol/clientCapabilities"].is_object());
                }
                let old = run("body_mode", json!([[mcp, false], method, "body"]));
                assert_eq!(old, json!({"hold":"original_required"}));
            }
        }
        bad("body_mode", json!([[MCP[1], 1], "read", "body"]));
        bad("body_mode", json!([[MCP[1], true], "read_bytes", "body"]));
    }

    #[test]
    fn requests_require_the_host_order_revision_and_offset() {
        let pin = "a".repeat(64);
        let host = json!([["a", 100], ["b", 9]]);
        let mut q = json!([[MCP[0], true], "reads", pin, host, [key("a")]]);
        let plan = run("body_bind", q.clone());
        let expected = json!({"ids":["a"],"revision":pin,"original":true});
        assert_eq!(plan["arguments"], expected);
        let stale = json!(["b".repeat(64), "a", 100]);
        for x in [json!([pin, "a", 9]), stale, key("other")] {
            q[4] = json!([x]);
            bad("body_bind", q.clone());
        }
        q[4] = json!([key("a"), key("a")]);
        bad("body_bind", q);
    }

    #[test]
    fn nibble_resume_requires_one_reply_and_contiguous_cuts() {
        let op = "body_decode";
        let bytes = (0u8..=255).cycle().take(4096).collect::<Vec<_>>();
        let parts = hex::encode(&bytes)
            .chars()
            .enumerate()
            .map(|(i, d)| json!([8, i, d]))
            .collect::<Vec<_>>();
        let mut q = json!([key("a"), 8, 4096, parts]);
        let got = run(op, q.clone());
        let body = json!([bytes, 4096, false]);
        assert_eq!(got, json!([key("a"), 4196, body, identity(&bytes)[1]]));
        let edits = json!([[0, 9], [1, 2], [1, 4], [2, "F"], [2, "x"]]);
        for edit in edits.as_array().unwrap() {
            let i = edit[0].as_u64().unwrap() as usize;
            let v = edit[1].clone();
            let mut wrong = q.clone();
            wrong[3][3][i] = v;
            bad(op, wrong);
        }
        q[3].as_array_mut().unwrap().pop();
        bad(op, q);
        let big = json!([key("x")[0], "x", u64::MAX]);
        bad(op, json!([big, 1, 1, [[1, 0, "ff"]]]));
        let good = json!([key("a"), 1, 1, [[1, 0, "f"], [1, 1, "f"]]]);
        assert_eq!(run(op, good)[2], json!([[255], 1, false]));
        bad(op, json!([key("a"), 1, 1, [[1, 0, "ff"], [1, 2, "f"]]]));
        bad(op, json!([key("a"), 1, 1, [[1, 0, "ffff"], [2, 4, "aa"]]]));
    }

    #[test]
    fn byte_lengths_are_exact_even_at_the_final_slice() {
        let op = "body_assemble";
        for n in [4095, 4096, 4097] {
            let q = json!([key("a"), n, [[0, "ff".repeat(n - 1)], [n - 1, "00"]]]);
            let got = run(op, q);
            if n > 4096 {
                assert_eq!(got, json!({"hold":"length"}));
            } else {
                let mut bytes = vec![255u8; n];
                bytes[n - 1] = 0;
                let want = json!([key("a"), 100 + n, [bytes, n, false], identity(&bytes)[1]]);
                assert_eq!(got, want);
            }
        }
        for (n, slices) in [(2, json!([[0, "00"]])), (1, json!([[0, "00"], [1, "ff"]]))] {
            let got = run(op, json!([key("a"), n, slices]));
            assert_eq!(got, json!({"hold":"length"}));
        }
        bad(op, json!([key("a"), 2, [[0, "ff"], [0, "ff"]]]));
        bad(op, json!([key("a"), 1, [[0, "f"], [0, "f"]]]));
        bad(op, json!([key("a"), 4097, [[0, "AB"]]]));
    }

    #[test]
    fn comparison_and_review_never_parse_display_as_bytes() {
        let op = "body_compare";
        let compare = |s: &str, v: Value| run(op, json!([key("bin"), s, v]))[1].clone();
        assert_eq!(compare("ff", original(b"ff")), "different");
        assert_eq!(compare("6666", original(b"ff")), "equal");
        assert_eq!(compare("6666", original(&[255])), "different");
        let display = json!(["display", "ff"]);
        assert_eq!(compare("ff", display), "original_read_needed");
        for v in [
            json!("ff"),
            json!(0),
            json!(["original",{"hex":"FF"}]),
            json!(["display",{"hex":"ff"}]),
            json!(["original",{"hex":"ff","other":1}]),
        ] {
            bad(op, json!([key("bin"), "ff", v]));
        }
        let review = |bytes: &[u8], kind: &str| {
            let q = json!([key("a"), bytes.len(), [[0, hex::encode(bytes)]]]);
            let got = run("body_assemble", q);
            run("body_review", json!([got[2], kind]))
        };
        let invalid = [0xc0, 0x80, 0];
        let text = "\0\u{fffd}\"\r\n\\";
        assert_eq!(review(&invalid, "text"), json!({"hold":"invalid_utf8"}));
        let hashed = |b: &[u8]| json!(["digest", identity(b)[1]]);
        assert_eq!(review(&invalid, "auto"), hashed(&invalid));
        assert_eq!(review(text.as_bytes(), "auto"), json!(["text", text]));
        assert_eq!(review(text.as_bytes(), "digest"), hashed(text.as_bytes()));
        bad("body_review", json!([[[255], 1, true], "text"]));
        bad("body_review", json!([[[256], 1, false], "digest"]));
    }

    #[test]
    fn first_change_uses_original_slices_before_escaping() {
        let (a, b, c) = (key("a"), key("b"), key("c"));
        let chunks = [identity(b"\"\\"), identity(b"\0x")];
        let want = json!([[a, chunks], [b, chunks], [c, chunks]]);
        let check = |body: &[u8]| {
            let got = json!([[b, original(body)], [a, original(b"\"\\\0x")]]);
            run("body_changes", json!([want, got]))
        };
        for (v, lo, hi) in [
            (b"\"\\\0y".as_slice(), 102, 104),
            (b"\"\\", 102, 104),
            (b"\"\\\0x\xff", 104, 105),
            (b"\\\"\0x", 100, 102),
        ] {
            let expected = json!({"mismatches":[["b",lo,hi]],"unresolved":["c"]});
            assert_eq!(check(v), expected);
        }
        let extra = json!([[key("d"), original(&[255])]]);
        bad("body_changes", json!([want, extra]));
    }

    #[test]
    fn denied_results_reveal_neither_literals_nor_references() {
        let raw = b"\xffmarker42";
        let h = identity(raw);
        let hidden = json!({"withheld":"not_paid","bytes":h[0],"sha256":h[1]});
        let refusal =
            json!({"refusal":"not_paid","bytes":h[0],"sha256":h[1],"message":hex::encode(raw)});
        let want = json!([["a", h], ["b", identity(b"marker42")]]);
        let q = json!([want, [["b", refusal], ["a", hidden]]]);
        let view = run("body_denials", q.clone());
        let redacted = json!({"reasons":["missing_scope","mismatch"],"requests":[]});
        assert_eq!(view, redacted);
        let mut wrong = q;
        wrong[1][1][1]["index"] = json!(0);
        bad("body_denials", wrong);
        let reply = json!(["original", hidden]);
        let deny = run("body_compare", json!([key("b"), hex::encode(raw), reply]));
        assert_eq!(deny, json!([key("b"), "withheld"]));
    }

    #[test]
    fn claims_join_independently_of_order_and_omit_blocked_aliases() {
        let (a, b, c) = (key("a"), key("b"), key("c"));
        let h = identity(&[255]);
        let bin = original(&[255]);
        let ok = run("body_compare", json!([a, "ff", bin]));
        let hidden = json!(["original",{"withheld":"not_paid","bytes":1,"sha256":h[1]}]);
        for on in [false, true] {
            let mut claims = [
                json!([a, "given", h, true]),
                json!([b, "paid", h, true]),
                json!([c, "paid", h, false]),
            ];
            if on {
                for (i, x) in [&bin, &bin, &hidden].into_iter().enumerate() {
                    claims[i].as_array_mut().unwrap().push(x.clone());
                }
            }
            let got = run("body_claims", json!([[ok], on, claims]));
            assert_eq!(got["reusable"][0], json!(["a", "given", h]));
            let unresolved = if on { json!(["c"]) } else { json!(["b", "c"]) };
            assert_eq!(got["unresolved"], unresolved);
            claims.reverse();
            let other = run("body_claims", json!([[ok], on, claims]));
            for field in ["reusable", "unresolved"] {
                let mut expected = got[field].clone();
                expected.as_array_mut().unwrap().reverse();
                assert_eq!(other[field], expected);
            }
            bad("body_claims", json!([[ok], !on, claims]));
        }
        for x in [hidden, Value::Null, original(b"ff")] {
            let claim = json!([a, "paid", h, true, x]);
            let v = run("body_claims", json!([[ok], true, [claim]]));
            assert_eq!(v, json!({"reusable":[],"unresolved":["a"]}));
        }
    }

    #[test]
    fn single_byte_originals_and_their_display_lookalikes() {
        let source = key("one");
        let op = "body_compare";
        for byte in 0..=255u8 {
            let raw = format!("{byte:02x}");
            let got = run(op, json!([source, raw, original(&[byte])]));
            assert_eq!(got, json!([source, "equal", identity(&[byte])]));
            if byte >= 128 {
                let txt = json!(["original", raw]);
                assert_eq!(run(op, json!([source, raw, txt]))[1], "different");
                let display = json!(["display", raw]);
                let view = run(op, json!([source, raw, display]));
                assert_eq!(view, json!([source, "original_read_needed"]));
            }
        }
    }

    fn wtn_projection(method: &str, bytes: &[u8], show: bool) -> Value {
        let h = identity(bytes);
        let value = if show {
            original(bytes)[1].take()
        } else {
            let k = if method == "read" {
                "refusal"
            } else {
                "withheld"
            };
            json!({(k):"not_paid","bytes":h[0],"sha256":h[1]})
        };
        let wire = match method {
            "read" if !show => value.clone(),
            "read" => json!({"value":value}),
            "reads" => json!({"items":[value]}),
            _ => json!({"items":[{"claim":"t","phase":"paid","text":value}]}),
        };
        json!([method, wire.to_string().len(), ["original", value]])
    }

    #[test]
    fn both_protocols_select_only_exact_visible_routes_in_384_cases() {
        #[rustfmt::skip]
        let bodies: [&[u8]; 16] = [
            b"\xff", b"ff", b"6666", b"\0", b"\n", b"\"", b"\\", b"\r\n",
            b"\x80", b"\xc0\x80", "한".as_bytes(), "\u{fffd}".as_bytes(), b"\t\\\"\0",
            b"wtn-z1:raw", &[0;4095], &[255;4096],
        ];
        let mut cases = 0;
        for actor in 0..=3 {
            let s = [1, 2, actor, 4];
            let orders = [[1, 1, 1, 2, 100, 0]];
            let seal = run("reader_seal", json!([s, orders, [], s, [], s, [1]]));
            let show = seal[1][0].as_bool().unwrap();
            assert_eq!(show, actor == 1 || actor == 2);
            for bytes in bodies {
                let h = identity(bytes);
                let mut routes = TOOLS.map(|m| wtn_projection(m, bytes, show));
                routes.reverse();
                for mcp in MCP {
                    for (i, method) in TOOLS.iter().enumerate() {
                        let row = &routes[2 - i];
                        let need = if i == 2 { "claim_body" } else { "body" };
                        let pin = (i == 1).then(|| key("t")[0].take());
                        let check = json!([key("t"), hex::encode(bytes), row[2]]);
                        let result = run("body_compare", check);
                        let q = json!([[mcp, true], need, show, h, pin, routes]);
                        let choice = run("body_route", q);
                        if show {
                            assert_eq!(result, json!([key("t"), "equal", h]));
                            assert_eq!(choice["method"], *method);
                            assert_eq!(choice["bytes"], row[1]);
                            assert_eq!(choice["arguments"]["original"], true);
                        } else {
                            assert_eq!(result, json!([key("t"), "withheld"]));
                            assert_eq!(choice, json!({"hold":"missing_scope"}));
                        }
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 384);
    }

    #[test]
    fn cheaper_display_and_inexact_routes_never_win() {
        let bin = original(&[255]);
        let h = identity(&[255]);
        let routes = json!([
            ["read", 5, ["display", "ff"]],
            ["reads", 8, original(b"ff")],
            ["claims", 24, bin]
        ]);
        let mut q = json!([[MCP[1], true], "body", true, h, null, routes]);
        let pick = |q: &Value| run("body_route", q.clone());
        assert_eq!(pick(&q)["method"], "claims");
        q[0][1] = false.into();
        assert_eq!(pick(&q), json!({"hold":"original_required"}));
        q[0][1] = true.into();
        q[5][2][2] = Value::Null;
        assert_eq!(pick(&q), json!({"hold":"no_exact_route"}));
        q[5] = json!([["claims", 25, bin], ["reads", 25, bin], ["read", 25, bin]]);
        assert_eq!(pick(&q)["method"], "read");
        q[4] = key("t")[0].take();
        assert_eq!(pick(&q)["method"], "reads");
        q[5][0][1] = json!(24);
        assert_eq!(pick(&q)["method"], "claims");
        q[2] = false.into();
        assert_eq!(pick(&q), json!({"hold":"missing_scope"}));
        q[5][0][1] = json!(1_000_000_001);
        bad("body_route", q);
    }
}
