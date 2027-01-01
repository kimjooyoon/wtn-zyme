mod bundle;
pub(crate) mod claim_build;
mod cost;
mod deciles;
pub(crate) mod duel;
mod enrollment;
mod manifest;
mod octets;
mod pins;
mod pipe;
mod probes;
mod queue;
mod renew;
mod resume;
mod review;
mod stream;
mod thresholds;
mod trial;

use crate::{Result, Value, hash, json};
use std::os::unix::fs::DirBuilderExt;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

pub(crate) fn link(graph: &mut crate::Graph, anchor: &str) {
    const ROOT: &str = "wtn-zyme/source/src/native";
    let keys: Vec<_> = crate::plan::catalog()
        .items
        .iter()
        .filter_map(|(id, item)| (item.family == "wtn-zyme#delivery_octets").then_some(id))
        .collect();
    for file in graph
        .data
        .files
        .range(ROOT.to_owned()..)
        .take_while(|f| f.starts_with(ROOT))
    {
        if file.ends_with(".rs")
            && (file == "wtn-zyme/source/src/native.rs" || file[ROOT.len()..].starts_with('/'))
        {
            graph
                .data
                .edges
                .insert((anchor.into(), "checked_by".into(), file.clone()));
            if file.starts_with("wtn-zyme/source/src/native/octets/") {
                for key in &keys {
                    graph
                        .data
                        .edges
                        .insert(((*key).clone(), "checked_by".into(), file.clone()));
                }
            }
            if file == duel::EPOCH_FILE
                || file.starts_with("wtn-zyme/source/src/native/duel/epochs/")
            {
                for id in duel::epoch_ids() {
                    graph
                        .data
                        .edges
                        .insert((id.into(), "checked_by".into(), file.clone()));
                }
            } else if file == duel::CLOSE_FILE
                || file.starts_with("wtn-zyme/source/src/native/duel/review/close/")
            {
                for id in duel::CLOSE_IDS {
                    graph
                        .data
                        .edges
                        .insert((id.into(), "checked_by".into(), file.clone()));
                }
            } else if file == duel::FLIGHT_FILE
                || file.starts_with("wtn-zyme/source/src/native/duel/review/flights/")
            {
                for id in duel::FLIGHT_IDS {
                    graph
                        .data
                        .edges
                        .insert((id.into(), "checked_by".into(), file.clone()));
                }
            } else if file == duel::REVIEW_FILE
                || file.starts_with("wtn-zyme/source/src/native/duel/review/")
            {
                graph.data.edges.insert((
                    duel::REVIEW_ID.into(),
                    "checked_by".into(),
                    file.clone(),
                ));
            }
            if file == duel::GATHER_FILE
                || file.starts_with("wtn-zyme/source/src/native/duel/gather/")
            {
                graph.data.edges.insert((
                    duel::GATHER_ID.into(),
                    "checked_by".into(),
                    file.clone(),
                ));
            }
        }
    }
}

const VECTORS: &[u8] = include_bytes!("../../ci/vectors.jsonl");
const BUNDLE: &[u8] = include_bytes!("../../proof/ledger/bundle.smt2");
const STREAM: &[u8] = include_bytes!("../../proof/ledger/stream.smt2");

fn replies(raw: &[u8]) -> Result<Vec<Value>> {
    if raw.len() > 1 << 20 {
        return Err("reply_size".into());
    }
    raw.strip_suffix(b"\n")
        .ok_or("reply_lf")?
        .split(|&x| x == b'\n')
        .map(|row| {
            if row.is_empty() || row.len() > 262144 {
                return Err("reply_frame".into());
            }
            Ok(serde_json::from_slice(row)?)
        })
        .collect()
}

struct Session(PathBuf);
impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn run(cmd: &mut Command, bytes: &[u8]) -> Result<Output> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdin.take().ok_or("input")?;
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || pipe.write_all(bytes));
        let out = child.wait_with_output()?;
        writer.join().map_err(|_| "input")??;
        Ok(out)
    })
}
fn isolated(bin: &Path, mode: &str) -> Result<(Session, Command)> {
    let path = std::env::temp_dir().join(format!(
        "zyme-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::DirBuilder::new().mode(0o700).create(&path)?;
    let dir = Session(path);
    let mut cmd = Command::new(bin);
    cmd.arg(mode)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("HOME", &dir.0)
        .env("TMPDIR", &dir.0)
        .current_dir(&dir.0);
    Ok((dir, cmd))
}
fn session(bin: &Path, mode: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    let (_dir, mut cmd) = isolated(bin, mode)?;
    let out = run(&mut cmd, bytes)?;
    if mode == "22" && bytes == b"[52,{}]\n" {
        if out.status.success() || !out.stdout.is_empty() || out.stderr != b"[13,0]\n" {
            return Err("stream_mode".into());
        }
    } else if !out.status.success() || !out.stderr.is_empty() {
        return Err("child".into());
    }
    Ok(out.stdout)
}

fn proof(fast: bool) -> Result<Value> {
    let mut model = BUNDLE.to_vec();
    let mut expected = "unsat\n".repeat(26) + &"sat\n".repeat(20);
    let stamp = hash(BUNDLE);
    let result = if fast {
        model.extend_from_slice(
            STREAM
                .strip_prefix(b"(include \"proof/ledger/bundle.smt2\")\n")
                .ok_or("eager")?,
        );
        expected.push_str(&"unsat\n".repeat(31));
        expected.push_str(&"sat\n".repeat(24));
        json!({"v":1,"model":hash(STREAM),"eager":stamp,"lemmas":31,"mutants":24,"eager_lemmas":26,"eager_mutants":20,
            "safety":"unsat","counterexamples":"sat","scope":"stream_refinement","op":71,"rows":[1,512],"bytes":262144,"dispatch":false,"promote":false})
    } else {
        json!({"v":1,"model":stamp,"lemmas":26,"mutants":20,"safety":"unsat","counterexamples":"sat",
        "scope":"pure_batch_contract","op":71,"rows":[1,512],"input_bytes":262144,"output_bytes":262144,
        "writes":false,"authority":[],"retry":false,"dispatch":false,"promote":false})
    };
    let out = run(Command::new("z3").args(["-T:8", "-in", "-smt2"]), &model)?;
    if !out.status.success() || !out.stderr.is_empty() || out.stdout != expected.as_bytes() {
        return Err("model".into());
    }
    Ok(result)
}

fn fixture(fast: bool) -> Result<Value> {
    let bytes: &[u8] = if fast {
        include_bytes!("../../ci/stream.json")
    } else {
        include_bytes!("../../ci/bundle.json")
    };
    let mut v: Value = serde_json::from_slice(bytes)?;
    Ok(v["gate"].take())
}

fn check(fast: bool, part: &str, bin: &Path) -> Result<Value> {
    let expected = fixture(fast)?;
    if part == "2" {
        let p = proof(fast)?;
        if p != expected["proof"] {
            return Err("proof_pin".into());
        }
        return Ok(p);
    }
    let pin = hash(VECTORS);
    if pin != fixture(false)?["matrix"]["vectors"] {
        return Err("vector_pin".into());
    }
    let binary = bin.canonicalize()?;
    let child = |data: &[u8]| session(&binary, "0", data);
    let rows = bundle::cases(VECTORS)?;
    let matrix = if fast {
        stream::verify(&rows, child)?
    } else {
        bundle::verify(&rows, child, &pin)?
    };
    if matrix != expected["matrix"] {
        return Err(format!("matrix:{}", hash(&serde_json::to_vec(&matrix)?)).into());
    }
    if part == "0" {
        return Ok(matrix);
    }
    let mut gate = json!({"matrix":matrix,"proof":proof(fast)?});
    if fast {
        let request = b"[71,[[\"save_review\",[null,0]]]]\n";
        let normal = child(request)?;
        if normal != b"[71,1,[[null]]]\n" || normal != session(&binary, "22", request)? {
            return Err("mode_22".into());
        }
        session(&binary, "22", b"[52,{}]\n")?;
        gate["renew"] = renew::check(child)?;
    }
    if gate != expected {
        return Err("matrix_gate".into());
    }
    Ok(gate)
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
    let bin = std::env::var_os("ZYME")
        .map(PathBuf::from)
        .unwrap_or_else(|| "target/debug/wtn-zyme".into());
    let result = match args {
        [op, dir, cases] if op == "156" => bundle::ranked::run(&bin, Path::new(dir), cases)?,
        [op] if op == "113" => duel::cover::probe()?,
        [op] if op == "108" => cost::plan(),
        [op, step] if op == "108" => cost::run(step)?,
        [op, rest @ ..]
            if matches!(op.as_str(), "60" | "61" | "62" | "63" | "64" | "65" | "66") =>
        {
            return review::entry(&bin, op, rest);
        }
        [op, repeats] if op == "18" => enrollment::compare(&bin, repeats.parse()?)?,
        [op, rest @ ..] if op == "92" => return claim_build::entry(rest),
        [op] if op == "67" => octets::capture(&bin, false)?,
        [op, mode] if op == "67" && mode == "1" => octets::capture(&bin, true)?,
        [op, mode, args @ ..] if op == "67" && mode == "2" => duel::entry(op, args)?,
        [op, rest @ ..] if op == "68" || op == "69" => duel::entry(op, rest)?,
        [op, rest @ ..] if op == "70" => duel::probe_epochs(rest)?,
        [op, rest @ ..] if op == "72" => duel::compare_commits(rest)?,
        [op, rest @ ..] if op == "73" => duel::columns::probe(&bin, rest)?,
        [op] if op == "74" => octets::retained::capture()?.0,
        [op, rest @ ..] if op == "75" => duel::columns::resident::probe(&bin, rest)?,
        [op] if op == "76" => duel::columns::heap::probe(&bin)?,
        [op] if op == "77" => octets::retained::positions::collect()?.0,
        [op] if op == "79" => duel::phase::probe()?,
        [op, mode] if op == "79" && mode == "1" => duel::phase::ranges::probe()?,
        [op] if op == "80" => duel::phase::commit::probe()?,
        [op] if op == "81" => duel::phase::events::probe()?,
        [op] if op == "87" || op == "89" => duel::columns::group::probe(&bin, op == "89")?,
        [op, mode] if op == "88" && mode == "4" => duel::columns::group::projection::probe(&bin)?,
        [op, rest @ ..] if op == "88" => return duel::columns::group::emit(&bin, rest),
        [op, n] if matches!(op.as_str(), "152" | "153" | "154") => {
            duel::phase::events::sequence::measure(n, op)?
        }
        [op, both, rest @ ..] if op == "154" && both == "153" && rest.len() == 5 => {
            let v = duel::entry(op, rest)?;
            println!("{}", v["control"]);
            v
        }
        [a, b, c, rest @ ..] if a == "152" && b == "154" && c == "153" && rest.len() == 5 => {
            duel::entry("series", rest)?
        }
        [op, rest @ ..] if matches!(op.as_str(), "152" | "153" | "154") => duel::entry(op, rest)?,
        [op] if op == "86" => duel::phase::events::recovery::probe()?,
        [op] if op == "90" || op == "91" => {
            use duel::phase::events::recovery::history;
            history::probe(if op == "90" {
                history::FULL
            } else {
                history::PICK
            })?
        }
        [op] if op == "82" => duel::phase::layout::probe()?,
        [op] if op == "93" => duel::phase::pack::probe()?,
        [op] if op == "94" => duel::phase::wire::probe()?,
        [op] if op == "95" => duel::phase::reduce::probe()?,
        [op] if op == "96" => duel::phase::sweep::probe()?,
        [op] if op == "97" => duel::phase::sweep::batch::probe()?,
        [op] if op == "100" => duel::phase::sweep::program::probe()?,
        [op] if op == "101" => duel::phase::sweep::cursor::probe()?,
        [op] if op == "109" => duel::phase::events::snapshot::probe()?,
        [op] if op == "110" => duel::phase::events::snapshot::stage::probe()?,
        [op] if op == "111" => duel::phase::events::snapshot::session::probe()?,
        [op] if op == "107" => duel::phase::events::matrix::probe()?,
        [op] if op == "106" => duel::phase::matrix::probe()?,
        [op] if op == "105" => duel::phase::sweep::patch::probe()?,
        [op] if op == "104" => duel::phase::sweep::minimize::probe()?,
        [op] if op == "103" => duel::phase::sweep::lowering::probe()?,
        [op] if op == "102" => duel::phase::events::program::probe()?,
        [op] if op == "98" => duel::phase::events::windows::probe()?,
        [op] if op == "112" || op == "99" => {
            use duel::phase::events::recovery::history;
            history::probe(if op == "112" {
                history::join::ARM
            } else {
                history::resume::ARM
            })?
        }
        [op, mode, root] if op == "85" && mode == "3" => {
            let trace = crate::advance::image::inputs::capture(Path::new(root))?;
            json!({"v":2,"direct_and_llvm":trace,"authority":[],"dispatch":false,"promote":false,"retry":false})
        }
        [op, mode, dir, target] if op == "85" => duel::original::entry(mode, dir, target)?,
        [op, rest @ ..] if op == "84" => return duel::columns::optimize::emit(&bin, rest),
        [op, file, args @ ..] if op == "83" => duel::columns::delta::read(file, args)?,
        [op] if op == "78" => duel::columns::lookup::host::collect(false)?,
        [op, mode] if op == "78" && mode == "1" => duel::columns::lookup::host::collect(true)?,
        [op, mode, file] if op == "78" && mode == "2" => duel::columns::lookup::host::probe(file)?,
        [op] if op == "53" => trial::feedback()?,
        [op] if op == "54" => queue::previews()?,
        [op] if op == "57" => trial::matrix()?,
        [op] if op == "58" => {
            let grid = queue::trial()?;
            eprintln!("{}", grid.get("each").ok_or("trial_grid")?);
            grid
        }
        [op, part]
            if matches!(op.as_str(), "71" | "22") && matches!(part.as_str(), "0" | "1" | "2") =>
        {
            check(op == "22", part, &bin)?
        }
        [op] if op == "55" => {
            let path = bin.canonicalize()?;
            let m = renew::check(|raw| session(&path, "0", raw))?;
            if m != fixture(true)?["renew"] {
                return Err("renew_pin".into());
            }
            m
        }
        _ => return Err("args".into()),
    };
    println!("{result}");
    Ok(true)
}

#[test]
fn rejects_oversized_or_truncated_streams() {
    for input in [b"\n".as_slice(), b"null", b"[]\n\n", &vec![b'x'; 262146]] {
        assert!(replies(input).is_err());
    }
    assert_eq!(
        replies(b"[]\nnull\n").unwrap(),
        vec![json!([]), Value::Null]
    );
}
