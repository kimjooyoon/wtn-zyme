use super::*;

pub(super) fn build() -> (String, Vec<Value>) {
    use std::fmt::Write as _;

    let deliveries: [(&str, &str, &[u8]); 6] = [
        ("private", "b", b"\xff"),
        ("bin", "p", b"\xff"),
        ("text", "p", b"ff"),
        ("escaped", "p", b"\0\t\n\"\\\xea\xb0\x80"),
        ("invalid", "p", b"\xc0\x80\0"),
        ("limit", "p", &[0xff; 4096]),
    ];
    let mut ledger = String::from("deposit p 100\ndeposit b 100\n");
    let mut rows = Vec::with_capacity(deliveries.len());
    let mut at = 0usize;
    for (id, payer, raw) in deliveries {
        let sha = hex::encode(Sha256::digest(raw));
        let hex = hex::encode(raw);
        let text = std::str::from_utf8(raw).ok();
        writeln!(ledger, "offer {id} {payer} 10 sha256-{sha}").unwrap();
        writeln!(ledger, "prove {id} maker {hex}").unwrap();
        rows.push(json!({
            "id":id,"payer":payer,"binary":text.is_none(),"size":raw.len(),
            "at":at,"sha":sha,"hex":hex,"text":text.unwrap_or_default()
        }));
        at += raw.len();
    }
    (ledger, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_ledger_pin_and_raw_offsets() {
        let (ledger, rows) = build();
        assert_eq!(
            hex::encode(Sha256::digest(ledger.as_bytes())),
            "f98418fbb10f7bfda2e4da896b98c725c65b6091fa82e7ac57951a472cecf560"
        );
        assert_eq!(ledger.len(), 8904);
        let expected = [
            ("private", "b", 0, 1, true),
            ("bin", "p", 1, 1, true),
            ("text", "p", 2, 2, false),
            ("escaped", "p", 4, 8, false),
            ("invalid", "p", 12, 3, true),
            ("limit", "p", 15, 4096, true),
        ];
        assert_eq!(rows.len(), expected.len());
        for (row, (id, payer, at, size, binary)) in rows.iter().zip(expected) {
            assert_eq!(row.as_object().unwrap().len(), 8);
            assert_eq!(row["id"], id);
            assert_eq!(row["payer"], payer);
            assert_eq!(row["at"], at);
            assert_eq!(row["size"], size);
            assert_eq!(row["binary"], binary);
            let digits = row["hex"].as_str().unwrap();
            let raw = hex::decode(digits).unwrap();
            assert_eq!(digits.len(), 2 * size);
            assert_eq!(raw.len(), size);
            assert_eq!(row["sha"], hex::encode(Sha256::digest(&raw)));
            assert_eq!(
                row["text"],
                if binary {
                    ""
                } else {
                    std::str::from_utf8(&raw).unwrap()
                }
            );
        }
    }

    #[test]
    fn same_display_does_not_identify_the_original() {
        let (_, rows) = build();
        assert_eq!(rows[0]["sha"], rows[1]["sha"]);
        assert_eq!(rows[1]["hex"], "ff");
        assert_eq!(rows[1]["hex"], rows[2]["text"]);
        assert_eq!(rows[2]["hex"], "6666");
        assert_ne!(rows[1]["sha"], rows[2]["sha"]);
        assert_eq!(rows[3]["text"], "\0\t\n\"\\\u{ac00}");
        assert_eq!(rows[3]["hex"], "00090a225ceab080");
        assert_eq!(rows[4]["hex"], "c08000");
        assert_eq!(rows[4]["text"], "");
    }

    #[test]
    fn limit_preserves_every_byte_and_the_final_lf() {
        let (ledger, rows) = build();
        let limit = &rows[5];
        let digits = "ff".repeat(4096);
        assert_eq!(limit["hex"], digits);
        assert_eq!(
            limit["at"].as_u64().unwrap() + limit["size"].as_u64().unwrap(),
            4111
        );
        assert!(ledger.ends_with(&format!("prove limit maker {digits}\n")));
    }
}
