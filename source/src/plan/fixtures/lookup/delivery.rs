use super::{Probe, digest, probe};
use serde_json::{Value, json};

const STAMP: [u64; 4] = [1, 2, 3, 7];

fn costs() -> Probe {
    let text = "\0\t\n\"\\한";
    let mut rows = vec![json!(["hidden", 0, "aa", false]); 100];
    rows.extend([
        json!(["a", 1, hex::encode(text), true]),
        json!(["b", 1, hex::encode(text), true]),
        json!(["c", 2, "ff", true]),
    ]);
    let mut items = vec![Value::Null; 100];
    items.extend([json!(text), json!(100), json!({"hex":"ff"})]);
    let sizes: Vec<_> = items.iter().map(|item| item.to_string().len()).collect();
    probe(
        "wtn-zyme#delivery_index.escaped_item_sizer",
        "page_costs",
        json!([STAMP, rows, ["original", false]]),
        json!([sizes, json!(items).to_string().len()]),
    )
}

fn prefix() -> Probe {
    let text = "\"\\\0한";
    let a = json!(["a", 11, hex::encode(text), true]);
    let b = json!(["b", 12, "ff", true]);
    let rows = json!([
        a,
        b,
        ["hidden", 11, hex::encode(text), false],
        a,
        ["c", 13, "6666", true],
        b
    ]);
    let items = json!([text,{"hex":"ff"},null,0]);
    let cap = json!([text,{"hex":"ff"},null,0,"ff"]).to_string().len() - 1;
    probe(
        "wtn-zyme#delivery_index.prefix_page_solver",
        "page_prefix",
        json!([STAMP, rows, ["original", false], null, cap]),
        json!({"items":items,"bytes":items.to_string().len(),"count":4,"next_index":4}),
    )
}

pub(super) fn cases() -> Vec<Probe> {
    let copies = json!([
        ["hidden1", 77, "ffaa", false],
        ["a", 77, "ffaa", true],
        ["hidden2", 77, "ffaa", false],
        ["b", 77, "ffaa", true],
        ["c", 78, "ffaa", true],
        ["hidden3", 78, "ffaa", false]
    ]);
    let rows = json!([
        ["a", 5, "aa", true],
        ["a", 5, "aa", true],
        ["b", 6, "bb", true],
        ["c", 7, "cc", true],
        ["d", 5, "aa", false],
        ["a", 5, "aa", true],
        ["e", 8, "ee", true],
        ["f", 9, "ff", true]
    ]);
    let visible = json!([
        ["a", [5, "aa"]],
        ["a", [5, "aa"]],
        ["b", [6, "bb"]],
        ["c", [7, "cc"]],
        ["d", null],
        ["a", [5, "aa"]],
        ["e", [8, "ee"]],
        ["f", [9, "ff"]]
    ]);
    let token = digest(&json!([
        "delivery_index/1",
        STAMP,
        false,
        false,
        1,
        visible
    ]));
    let mode = json!(["hex", false]);
    vec![
        probe(
            "wtn-zyme#delivery_index.source_slot_registry",
            "page_slots",
            json!([STAMP, rows]),
            json!([7, 5, [0, 0, 1, 2, null, 0, 3, 4]]),
        ),
        probe(
            "wtn-zyme#delivery_index.withheld_position_mask",
            "page_mask",
            json!([STAMP, copies]),
            json!([null, "a", null, "b", "c", null]),
        ),
        probe(
            "wtn-zyme#delivery_index.visible_anchor_selection",
            "page_anchors",
            json!([STAMP, copies, true]),
            json!([null, 1, null, 1, 1, null]),
        ),
        costs(),
        probe(
            "wtn-zyme#delivery_index.alias_mode_selection",
            "page_mode",
            json!([
                STAMP,
                [
                    ["a", 1, "ff", false],
                    ["b", 2, "ff", true],
                    ["c", 3, "6666", true],
                    ["d", 4, "ff", true]
                ],
                "hex"
            ]),
            json!([true, 20, 3]),
        ),
        prefix(),
        probe(
            "wtn-zyme#delivery_index.oversize_head_fallback",
            "page_fallback",
            json!([
                true,
                12,
                13,
                7,
                [["read", 1, 8], ["project", 3, 9], ["project", 7, 14]]
            ]),
            json!({"hold":"oversize_head"}),
        ),
        probe(
            "wtn-zyme#delivery_index.suffix_cursor_binding",
            "page_suffix",
            json!([STAMP, rows, mode, null, 6, 1]),
            json!([1, token]),
        ),
        probe(
            "wtn-zyme#delivery_index.missing_range_plan",
            "page_ranges",
            json!([STAMP, rows, mode, [1, token], [[2, STAMP, "b", 6, "bb"]]]),
            json!({"ranges":[[1,2],[3,4],[6,8]],"slots":[["read",0,0],["cache",1],
                ["read",1,0],null,["read",0,0],["read",2,0],["read",2,1]]}),
        ),
        probe(
            "wtn-zyme#delivery_index.visible_row_materializer",
            "page_expand",
            json!([STAMP,copies,["original",false],null,[null,{"hex":"ffaa"},null,1,{"hex":"ffaa"},null]]),
            json!([null, "ffaa", null, "ffaa", "ffaa", null]),
        ),
    ]
}
