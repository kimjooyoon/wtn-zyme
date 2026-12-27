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
        agent
            .request(&json!([63, ["run", name, args], 4096]))
            .unwrap()[1]
            .take()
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
        for (n, op) in [
            "mode", "bind", "decode", "compare", "review", "changes", "assemble", "denials",
            "claims", "route",
        ]
        .iter()
        .enumerate()
        {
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
                assert_eq!(
                    r["arguments"],
                    if method == "claims" {
                        json!({"original":true,"include_text":true})
                    } else {
                        json!({"original":true})
                    }
                );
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
        let mut q = json!([
            [MCP[0], true],
            "reads",
            pin,
            [["a", 100], ["b", 9]],
            [key("a")]
        ]);
        let plan = run("body_bind", q.clone());
        assert_eq!(
            plan["arguments"],
            json!({"ids":["a"],"revision":pin,"original":true})
        );
        for x in [
            json!([pin, "a", 9]),
            json!(["b".repeat(64), "a", 100]),
            key("other"),
        ] {
            q[4] = json!([x]);
            bad("body_bind", q.clone());
        }
        q[4] = json!([key("a"), key("a")]);
        bad("body_bind", q);
    }

    #[test]
    fn nibble_resume_requires_one_reply_and_contiguous_cuts() {
        let op = "body_decode";
        let bytes = (0u8..=255).collect::<Vec<_>>();
        let parts = hex::encode(&bytes)
            .chars()
            .enumerate()
            .map(|(i, d)| json!([8, i, d]))
            .collect::<Vec<_>>();
        let mut q = json!([key("a"), 8, 256, parts]);
        let got = run(op, q.clone());
        assert_eq!(
            got,
            json!([key("a"), 356, [bytes, 256, false], identity(&bytes)[1]])
        );
        for (i, v) in [
            (0, json!(9)),
            (1, json!(2)),
            (1, json!(4)),
            (2, json!("F")),
            (2, json!("x")),
        ] {
            let mut wrong = q.clone();
            wrong[3][3][i] = v;
            bad(op, wrong);
        }
        q[3].as_array_mut().unwrap().pop();
        bad(op, q);
        bad(
            op,
            json!([[key("x")[0], "x", u64::MAX], 1, 1, [[1, 0, "ff"]]]),
        );
        assert_eq!(
            run(op, json!([key("a"), 1, 1, [[1, 0, "f"], [1, 1, "f"]]]))[2],
            json!([[255], 1, false])
        );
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
                assert_eq!(
                    got,
                    json!([key("a"), 100 + n, [bytes, n, false], identity(&bytes)[1]])
                );
            }
        }
        for (n, slices) in [(2, json!([[0, "00"]])), (1, json!([[0, "00"], [1, "ff"]]))] {
            assert_eq!(
                run(op, json!([key("a"), n, slices])),
                json!({"hold":"length"})
            );
        }
        bad(op, json!([key("a"), 2, [[0, "ff"], [0, "ff"]]]));
        bad(op, json!([key("a"), 1, [[0, "f"], [0, "f"]]]));
    }

    #[test]
    fn comparison_and_review_never_parse_display_as_bytes() {
        let op = "body_compare";
        let compare = |s: &str, v: Value| run(op, json!([key("bin"), s, v]))[1].clone();
        assert_eq!(compare("ff", original(b"ff")), "different");
        assert_eq!(compare("6666", original(b"ff")), "equal");
        assert_eq!(compare("6666", original(&[255])), "different");
        assert_eq!(
            compare("ff", json!(["display", "ff"])),
            "original_read_needed"
        );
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
            let got = run(
                "body_assemble",
                json!([key("a"), bytes.len(), [[0, hex::encode(bytes)]]]),
            );
            run("body_review", json!([got[2], kind]))
        };
        let invalid = [0xc0, 0x80, 0];
        let text = "\0\u{fffd}\"\r\n\\";
        assert_eq!(review(&invalid, "text"), json!({"hold":"invalid_utf8"}));
        assert_eq!(
            review(&invalid, "auto"),
            json!(["digest", identity(&invalid)[1]])
        );
        assert_eq!(review(text.as_bytes(), "auto"), json!(["text", text]));
        assert_eq!(
            review(text.as_bytes(), "digest"),
            json!(["digest", identity(text.as_bytes())[1]])
        );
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
            assert_eq!(
                check(v),
                json!({"mismatches":[["b",lo,hi]],"unresolved":["c"]})
            );
        }
        bad(
            "body_changes",
            json!([want, [[key("d"), original(&[255])]]]),
        );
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
        assert_eq!(
            view,
            json!({"reasons":["missing_scope","mismatch"],"requests":[]})
        );
        let mut wrong = q;
        wrong[1][1][1]["index"] = json!(0);
        bad("body_denials", wrong);
        let deny = run(
            "body_compare",
            json!([key("b"), hex::encode(raw), ["original", hidden]]),
        );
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
            let mut claims = json!([
                [a, "given", h, true],
                [b, "paid", h, true],
                [c, "paid", h, false]
            ]);
            if on {
                for (i, x) in [bin.clone(), bin.clone(), hidden.clone()]
                    .into_iter()
                    .enumerate()
                {
                    claims[i].as_array_mut().unwrap().push(x);
                }
            }
            let got = run("body_claims", json!([[ok], on, claims]));
            assert_eq!(got["reusable"][0], json!(["a", "given", h]));
            assert_eq!(
                got["unresolved"],
                if on { json!(["c"]) } else { json!(["b", "c"]) }
            );
            claims.as_array_mut().unwrap().reverse();
            let other = run("body_claims", json!([[ok], on, claims]));
            assert_eq!(
                other["reusable"].as_array().unwrap().len(),
                1 + usize::from(on)
            );
            assert!(
                other["unresolved"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("c"))
            );
            bad("body_claims", json!([[ok], !on, claims]));
        }
        for x in [hidden, Value::Null, original(b"ff")] {
            let v = run(
                "body_claims",
                json!([[ok], true, [[a, "paid", h, true, x]]]),
            );
            assert_eq!(v, json!({"reusable":[],"unresolved":["a"]}));
        }
    }

    #[test]
    fn both_protocols_select_only_exact_visible_routes_in_384_cases() {
        let bodies: &[&[u8]] = &[
            b"\xff",
            b"ff",
            b"6666",
            b"\0",
            b"\n",
            b"\"",
            b"\\",
            b"\r\n",
            b"\x80",
            b"\xc0\x80",
            "한".as_bytes(),
            "�".as_bytes(),
            b"\t\\\"\0",
            b"wtn-z1:raw",
            &[0; 4095],
            &[255; 4096],
        ];
        let mut cases = 0;
        for mcp in MCP {
            for (i, method) in TOOLS.iter().enumerate() {
                for actor in 0..=3 {
                    let visible = actor == 1 || actor == 2;
                    for &bytes in bodies {
                        let h = identity(bytes);
                        let reply = if visible {
                            original(bytes)
                        } else {
                            let kind = if i == 0 { "refusal" } else { "withheld" };
                            json!(["original",{(kind):"not_paid","bytes":h[0],"sha256":h[1]}])
                        };
                        let q = json!([key("t"), hex::encode(bytes), reply]);
                        let result = run("body_compare", q);
                        let route =
                            json!([[mcp, true], "body", visible, h, null, [[method, 80, reply]]]);
                        let choice = run("body_route", route);
                        if visible {
                            assert_eq!(result, json!([key("t"), "equal", h]));
                            assert_eq!(choice["method"], *method);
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
}
