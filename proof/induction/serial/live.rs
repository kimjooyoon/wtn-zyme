use serde_json::{Value, from_value};
use std::{env, fmt::Write, fs};

fn emit(row: &Value) -> String {
    let kind = match row[0].as_str().unwrap() {
        name @ ("plain" | "learned" | "data" | "lookup" | "feedback" | "image") => name,
        _ => unreachable!(),
    };
    let reply = if kind == "plain" {
        let bytes: Vec<u8> = from_value(row[1].clone()).unwrap();
        format!(".binary {bytes:?}")
    } else if row[1].is_null() {
        ".page none".to_string()
    } else {
        let key: u32 = from_value(row[1].clone()).unwrap();
        format!(".page (some {key})")
    };
    let seen = if row[2].is_null() {
        "none".to_string()
    } else {
        let (live, programs): (Vec<u32>, Vec<u32>) = from_value(row[2].clone()).unwrap();
        format!("some ({live:?},{programs:?})")
    };
    format!("⟨.{kind},{reply},{seen}⟩")
}

pub fn write(trials: &[Value]) {
    let mut text = String::from(
        "import SerialAudit\nnamespace Handles.Serial\nset_option maxRecDepth 4096\nset_option maxHeartbeats 4000000\n",
    );
    let mut names = vec![];
    for (i, t) in trials.iter().enumerate() {
        let n: u32 = from_value(t["seed"].clone()).unwrap();
        let items = t["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(emit)
            .collect::<Vec<_>>();
        let name = format!("trial{i}");
        writeln!(
            text,
            "def {name} : Trial := ⟨{n},[\n  {}]⟩",
            items.join(",\n  ")
        )
        .unwrap();
        names.push(name);
    }
    writeln!(text, "def trials : List Trial := [{}]", names.join(",")).unwrap();
    text.push_str(
        "theorem observed : trials.all Trial.checked = true := by decide +kernel
theorem completed : ∀ t ∈ trials, Verified t := by
  intro t present
  exact verified (List.all_eq_true.mp observed t present)
run_cmd Refine.inspectProofs [\x60\x60observed,\x60\x60completed]
end Handles.Serial\n",
    );
    fs::write(env::var_os("SERIAL_CASES").unwrap(), text).unwrap();
}
