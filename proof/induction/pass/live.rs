use super::*;
use std::{fmt::Write, fs};

fn rows(values: impl Iterator<Item = String>) -> String {
    format!("[{}]", values.collect::<Vec<_>>().join(","))
}

fn trace(trial: &Trial, observed: &Trace, [mask, view]: Profile) -> String {
    let events = rows(trial.input.iter().map(|x| match x {
        Ok(row) => format!(".inr {row:?}"),
        Err((code, i)) => format!(".inl ({code},{i})"),
    }));
    let stop = trial
        .reject
        .map_or_else(|| "none".into(), |i| format!("some {i}"));
    let calls = rows(
        observed
            .calls
            .iter()
            .map(|(i, [o, w, a, n], r)| format!("⟨{i},⟨{o},{w},{a},{n}⟩,{r:?}⟩")),
    );
    let verdict = match &observed.verdict {
        Ok((state, last, n, k)) => format!(".inr ⟨{state:?},{last:?},{n},{k}⟩"),
        Err((c, i)) => format!(".inl ({c},{i})"),
    };
    format!(
        "⟨{mask},{view},{events},{stop},⟨{},{calls},{verdict}⟩⟩",
        observed.pulls
    )
}

pub(super) fn capture(layout: Layout, bytes: &[u8], tests: &[u8]) -> String {
    assert_eq!(bytes.len(), 141);
    assert_eq!(&bytes[5..9], &[0, 5, 5, 0]);
    let code = bytes[9..94]
        .as_chunks::<17>()
        .0
        .iter()
        .map(|r| {
            [
                u64::from(r[0]),
                u64::from_le_bytes(r[1..9].try_into().unwrap()),
                u64::from_le_bytes(r[9..17].try_into().unwrap()),
            ]
        })
        .collect::<Vec<_>>();
    let roots = bytes[94..109]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[op, lo, hi]| [u16::from(op), u16::from_le_bytes([lo, hi]), 0])
        .collect::<Vec<_>>();
    let Layout {
        ids: [k, a, b, c, d],
        test,
        arg,
    } = layout;
    let source = 4 * tests.iter().position(|&op| op == test).unwrap()
        + layout.ids[1..].iter().position(|&i| i == arg).unwrap();
    format!("⟨source{source},⟨{k},{a},{b},{c},{d},{test},{arg}⟩,{code:?},{roots:?}⟩")
}

pub(super) fn write(sources: &[String], captures: &[String], samples: &[Sample]) {
    let mut text = String::from(
        "import PassGraphAudit\nnamespace PassGraph\nset_option maxRecDepth 32768\nset_option maxHeartbeats 8000000\n",
    );
    for (i, packet) in sources.iter().enumerate() {
        writeln!(text, "def source{i} : Zyme.Packet := {packet}").unwrap();
    }
    let observations = samples
        .iter()
        .flat_map(|sample| {
            sample
                .trials
                .iter()
                .map(|(t, o)| trace(t, o, sample.profile))
        })
        .collect::<Vec<_>>();
    writeln!(
        text,
        "def observations : List Example := [\n  {}]",
        observations.join(",\n  ")
    )
    .unwrap();
    writeln!(
        text,
        "def captures : List Capture := [\n  {}]",
        captures.join(",\n  ")
    )
    .unwrap();
    writeln!(text,"theorem recorded : observations.length = {} ∧ observations.all Example.checked = true := by decide +kernel",observations.len()).unwrap();
    writeln!(text,"theorem decoded : captures.length = {} ∧ captures.all Capture.checked = true := by decide +kernel",captures.len()).unwrap();
    text.push_str(
        "theorem unique_records : (captures.map (fun c => narrow c.layout)).Nodup :=
  different_bytes decoded.2 (by decide +kernel)
theorem distinct_tests :
    Zyme.meaning source0 = Zyme.meaning source4 ∧ pack source0 ≠ pack source4 := by
  apply same_output <;> decide +kernel
theorem rejected : (observations[2]?.map (fun x => (corrupt x).map Example.checked)) =
    some (List.replicate 4 false) := by decide +kernel
theorem checked_streams : ∀ c ∈ captures, Certified c ∧
    ∀ x ∈ observations, x.agrees (expand c.target (narrow c.layout)) := by
  intro c present
  have proof := certified (List.all_eq_true.mp decoded.2 c present)
  exact ⟨proof,fun x hx => proof.trace x (List.all_eq_true.mp recorded.2 x hx)⟩
run_cmd Adaptive.Direct.inspectProofs [\x60\x60recorded,\x60\x60decoded,\x60\x60unique_records,
  \x60\x60distinct_tests,\x60\x60rejected,\x60\x60checked_streams]
end PassGraph\n",
    );
    fs::write(env::var_os("PASS_CASES").unwrap(), text).unwrap();
}
