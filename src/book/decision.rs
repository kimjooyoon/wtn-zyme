const ADD: &str = "wtn.add+snapshot";
pub const READ: &str = "verified_prefixes_or_hold";
pub type Spec = (&'static str, u64, usize, &'static str, &'static str);
pub const TABLES: [Spec; 10] = [
    ("event_commit", 114, 0, ADD, "wtn_commit_events"),
    ("event_windows", 128, 6, ADD, "wtn_commit_windows"),
    ("event_program", 131, 8, ADD, "wtn_commit_window_program"),
    (
        "event_matrix",
        136,
        9,
        "wtn.add+mcp.phases",
        "wtn_commit_matrix",
    ),
    ("event_snapshot", 142, 10, ADD, "wtn_commit_snapshot"),
    ("event_stage", 144, 11, ADD, "snapshot_stage"),
    ("event_history", 120, 4, READ, "wtn_event_history"),
    ("event_pick", 121, 5, READ, "wtn_event_pick"),
    ("event_resume", 120, 7, READ, "wtn_window_history"),
    ("history_join", 146, 13, READ, "wtn_history_join"),
];
