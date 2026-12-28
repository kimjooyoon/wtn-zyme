use super::{Session, pipe};
use crate::{Result, Value, hash, json};
use launch::{path, write};
use std::{fs, path::Path};
mod boundaries;
mod choice;
pub(crate) mod columns;
mod controls;
mod corpus;
#[cfg(test)]
mod corpus_tests;
mod epochs;
pub(super) use epochs::probe as probe_epochs;
mod fused;
pub(super) use fused::compare as compare_commits;
mod gather;
mod launch;
mod meter;
pub(crate) mod original;
pub(super) mod phase;
mod race;
mod receipt;
pub(crate) use receipt::wire::LIMITS as RECEIPT_LIMITS;
mod review;
mod rules;
mod scale;
mod scatter;
mod trials;
pub(crate) const GATHER_ID: &str = "wtn-zyme#ledger_refinement.snapshot_field_projection";
pub(crate) const GATHER_FILE: &str = "wtn-zyme/source/src/native/duel/gather.rs";
pub(crate) const GATHER_PROOF: (&str, &[u8]) = (
    "proof/ledger/gather.smt2",
    include_bytes!("../../../proof/ledger/gather.smt2"),
);
pub(crate) const REVIEW_ID: &str = review::ID;
pub(crate) const TRIAL_FILE: &str = review::paired::FILE;
pub(crate) use epochs::{FILE as EPOCH_FILE, ids as epoch_ids};
pub(crate) use review::close::{FILE as CLOSE_FILE, IDS as CLOSE_IDS, PROOF as CLOSE_PROOF};
pub(crate) use review::flights::{FILE as FLIGHT_FILE, IDS as FLIGHT_IDS, PROOF as FLIGHT_PROOF};
pub(crate) use review::tickets::FILE as TABLE_FILE;
pub(crate) use scale::FILE as SCALE_FILE;
pub(crate) use scatter::FILE as SCATTER_FILE;
pub(crate) use scatter::short::FILE as SHORT_FILE;
pub(crate) const OPTIONAL_PROOFS: [(&str, (&str, &[u8])); 42] = [
    (phase::events::program::FILE, phase::events::program::PROOF),
    (phase::sweep::cursor::FILE, phase::sweep::cursor::PROOF),
    (phase::sweep::program::FILE, phase::sweep::program::PROOF),
    (history::resume::FILE, history::resume::PROOF),
    (phase::events::windows::FILE, phase::events::windows::PROOF),
    (phase::sweep::batch::FILE, phase::sweep::batch::PROOF),
    (original::FILE, original::MODEL),
    (crate::change::FILE, crate::change::MODEL),
    (REVIEW_FILE, REVIEW_PROOF),
    (GATHER_FILE, GATHER_PROOF),
    (FLIGHT_FILE, FLIGHT_PROOF),
    (CLOSE_FILE, CLOSE_PROOF),
    (SCALE_FILE, scale::PROOF),
    (SCATTER_FILE, scatter::PROOF),
    (TABLE_FILE, review::tickets::PROOF),
    (fused::FILE, fused::PROOF),
    (EPOCH_FILE, epochs::PROOF),
    (phase::FILE, phase::PROOF),
    (phase::commit::FILE, phase::commit::PROOF),
    (phase::events::FILE, phase::events::PROOF),
    (recovery::FILE, recovery::PROOF),
    (phase::layout::FILE, phase::layout::PROOF),
    (phase::pack::FILE, phase::pack::PROOF),
    (phase::wire::FILE, phase::wire::PROOF),
    (phase::reduce::FILE, phase::reduce::PROOF),
    (phase::sweep::FILE, phase::sweep::PROOF),
    (phase::sweep::WINDOW, phase::sweep::MODEL),
    (columns::delta::FILE, columns::delta::PROOF),
    (columns::optimize::FILE, columns::optimize::PROOF),
    (columns::group::FILE, columns::group::PROOF),
    (columns::group::window::FILE, columns::group::window::PROOF),
    (history::FILE, history::PROOF),
    (history::PICK_FILE, history::PICK_PROOF),
    (columns::FILE, columns::PROOF),
    (columns::ACCESS_FILE, columns::ACCESS_PROOF),
    (columns::resident::FILE, columns::resident::PROOF),
    (columns::heap::FILE, columns::heap::PROOF),
    (columns::bindings::FILE, columns::bindings::PROOF),
    (columns::schedule::FILE, columns::schedule::PROOF),
    (columns::restart::FILE, columns::restart::PROOF),
    (columns::lookup::FILE, columns::lookup::PROOF),
    (columns::lookup::cache::FILE, columns::lookup::cache::MODEL),
];
pub(crate) const REVIEW_FILE: &str = review::PATH;
pub(crate) const REVIEW_PROOF: (&str, &[u8]) = review::PROOF;
const SCOPE: [u64; 10] = [
    511,
    0,
    65535,
    0,
    65535,
    0,
    65535,
    1 << 56,
    4_000_000_000,
    65536,
];
const PAIRS: usize = crate::plan::MIN_PAIRS;
const WARM: usize = 3;
const SUBJECTS: [(usize, u16); 2] = [(512, 0), (683, 97)];
const VARIANTS: [u8; 4] = [70, 72, 71, 73];
type Row = [u64; 6];

pub(super) fn check(ok: bool, reason: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(reason.into()) }
}

struct Task {
    batch: Vec<u8>,
    reads: Vec<u8>,
    answers: Vec<u8>,
    ack: Vec<u8>,
}

impl Task {
    fn new((rounds, salt): (usize, u16)) -> Result<Self> {
        let [batch, reads, answers] = corpus::make(rounds, salt).ok_or("pair_corpus")?;
        let ack = format!("{{\"added\":{}}}\n", rounds * 6).into_bytes();
        Ok(Self {
            batch,
            reads,
            answers,
            ack,
        })
    }

    fn io(&self, mode: u8) -> (&[u8], &[u8]) {
        if mode % 2 == 1 {
            (&self.reads, &self.answers)
        } else {
            (&self.batch, &self.ack)
        }
    }

    fn run(&self, bin: &Path, mode: u8) -> Result<[u64; 2]> {
        let seed = if mode % 2 == 1 {
            self.batch.as_slice()
        } else {
            b""
        };
        let dir = launch::fresh(seed)?;
        let (input, expected) = self.io(mode);
        let result = launch::measured(bin, mode, &dir.0, input, expected.len())?;
        launch::image(&dir.0, &self.batch)?;
        check(
            result.status.success() && result.stderr.is_empty(),
            "pair_status",
        )?;
        if result.stdout != expected {
            let at = result
                .stdout
                .iter()
                .zip(expected)
                .take_while(|(a, b)| a == b)
                .count();
            return Err(format!("pair_output/{mode}/{at}").into());
        }
        Ok(result.costs)
    }

    fn pair(&self, wt: &Path, zy: &Path, mode: u8) -> Result<Vec<Row>> {
        let mut rows = Vec::with_capacity(PAIRS);
        for n in 0..WARM + PAIRS {
            let order = (n + WARM) % 2;
            let mut times = [[0u64; 2]; 2];
            for arm in [order, 1 - order] {
                times[arm] = if arm == 0 {
                    self.run(wt, mode % 2)?
                } else {
                    self.run(zy, mode)?
                };
            }
            if n >= WARM {
                let [[a, b], [c, d]] = times;
                rows.push([(n - WARM) as u64, order as u64, a, b, c, d]);
            }
        }
        Ok(rows)
    }
}

fn refusals(wt: &Path, zy: &Path) -> Result<[usize; 3]> {
    let seed = b"deposit a0 100\n";
    let dir = launch::fresh(seed)?;
    let mut counts = [0; 3];
    for input in [
        &b"withdraw a0 99999\n"[..],
        b"deposit a0 1\nwithdraw a0 99999\ngrant a0 3\n",
    ] {
        let out = launch::run(wt, 0, &dir.0, input, 4096)?;
        launch::image(&dir.0, seed)?;
        check(
            !out.status.success()
                && [&out.stdout, &out.stderr]
                    .iter()
                    .any(|b| b.windows(7).any(|w| w == b"refused")),
            "pair_refusal",
        )?;
        counts[0] += 1;
    }
    for (i, mode) in [70, 72].into_iter().enumerate() {
        let dir = launch::fresh(seed)?;
        counts[i + 1] = controls::verify(zy, mode, &dir.0, seed)?;
        counts[i + 1] += boundaries::boundaries(zy, mode)?;
        launch::image(&dir.0, seed)?;
    }
    Ok(counts)
}

fn tools(binding: &Value, platform: &str, base: Option<&str>) -> Result<Value> {
    let wt = path("WTN")?;
    let zy = path("ZYME_BRIDGE")?;
    let meter = path("ZYME_METER")?;
    let heap = path("ZYME_HEAP")?;
    let build = scale::build::collect(base, [&zy, &meter, &heap])?;
    scale::build::verify(&build, binding["source"][1].as_u64().ok_or("pair_run")?)?;
    let mut start = std::time::Instant::now();
    let mut elapsed = || {
        let end = std::time::Instant::now();
        let delta = end.duration_since(start).as_nanos();
        start = end;
        delta
    };
    let digests = |path: &Path| -> Result<String> { Ok(hash(&fs::read(path)?)) };
    let bins = [digests(&wt)?, digests(&zy)?];
    check(bins[0] != bins[1], "pair_same_binary")?;
    let monitor = digests(&meter)?;
    let allocator = digests(&heap)?;
    check(allocator != monitor, "pair_heap_binary")?;
    let probe = launch::probe(&meter)?;
    let rejected = refusals(&wt, &zy)?;
    let winners = [race::race(&zy, 70)?, race::race(&zy, 72)?];
    let control_ns = elapsed();
    let (rows, short) = scatter::short::collect(&wt, &zy)?;
    let small_ns = elapsed();
    let (scaled, scatter) = scale::collect(&wt, &zy, &rows, short)?;
    let scale_ns = elapsed();
    let recovery = review::collect(Some(&wt))?;
    let paired = review::paired::collect(&meter, &wt)?;
    let flights = review::flights::collect(&meter, &wt)?;
    let close = review::close::collect(&meter, &wt)?;
    let recovery_ns = elapsed();
    let gather = gather::collect(&wt, &zy)?;
    let clocks = [control_ns, small_ns, scale_ns, recovery_ns, elapsed()];
    let fused = fused::collect(&wt, &zy)?;
    let epochs = epochs::collect(&meter, [&wt, &zy])?;
    let columns = columns::collect(&meter)?;
    let (mut phase, packed, reduced) = phase::collect::<true>(&wt, &zy, &meter)?;
    let records = phase.as_array_mut().ok_or("phase_series")?;
    records.push(phase::commit::collect(&wt, &zy, &meter)?);
    records.push(phase::events::collect(&wt, &zy, &meter)?);
    records.push(phase::layout::collect(&wt, &zy, &meter, &heap)?);
    let wire = phase::wire::collect(&heap, &packed)?;
    records.extend([packed, wire, reduced]);
    records.push(phase::sweep::collect(&wt, &zy, &meter)?);
    records.extend(phase::sweep::program::dual(&wt, &zy, &meter)?);
    records.push(phase::sweep::cursor::collect(&heap)?);
    check(
        columns[5][0] == allocator && allocator == digests(&heap)?,
        "pair_heap_changed",
    )?;
    check(bins == [digests(&wt)?, digests(&zy)?], "pair_binary_change")?;
    check(monitor == digests(&meter)?, "pair_meter_changed")?;
    let mut raw = json!({"bins":bins,"rejected":rejected,"winners":winners,"samples":rows,"review":recovery,"gather":gather,
        "meter":["wait4_child_ns_B",monitor,probe],"paired":paired,"flights":flights,"close":close,
        "scale":[build,clocks,scaled],"scatter":scatter,"fused":fused,"epochs":epochs,"columns":columns,"phase":phase});
    raw["seal"] = trials::seal(binding, platform, &raw)?.into();
    Ok(raw)
}

pub(super) fn entry(op: &str, args: &[String]) -> Result<Value> {
    let [graph, run, attempt, rest @ ..] = args else {
        return Err("pair_args".into());
    };
    let raw = crate::gate::read(graph, 8 << 20)?;
    let data = crate::record::record(&raw)?;
    let binding = receipt::binding(&data, &hash(&raw), run.parse()?, attempt.parse()?)?;
    match (op, rest) {
        ("68", tail) if tail.len() <= 1 => {
            let sha = pipe::exchange(
                std::process::Command::new("git").args([
                    "--no-replace-objects",
                    "rev-parse",
                    "--verify",
                    "HEAD",
                ]),
                b"",
                64,
                "pair_head",
            )?;
            let pins = crate::record::record(include_bytes!("../../../ci/source.json"))?;
            super::pins::check(&pins, &data, std::str::from_utf8(&sha)?.trim_end())?;
            let platform = match (std::env::consts::ARCH, std::env::consts::OS) {
                ("aarch64", "macos") => "arm64_apple",
                ("aarch64", "linux") => "arm64_linux",
                _ => return Err("pair_host".into()),
            };
            rules::prove()?;
            let trial = tools(&binding, platform, tail.first().map(String::as_str))?;
            receipt::wire::encode(receipt::issue(&binding, platform, &trial)?)
        }
        ("67" | "69", [file, previous @ ..]) if previous.len() <= usize::from(op == "69") => {
            let r = receipt::wire::read(file)?;
            check(r["binding"] == binding, "pair_binding")?;
            columns::version(&data, &r)?;
            receipt::verify(&binding, &r)?;
            if op == "67" {
                return r["raw"]["columns"]
                    .get(1)
                    .cloned()
                    .ok_or("column_missing".into());
            }
            let mut sample = receipt::samples(&binding);
            if let [path] = previous {
                let mut old = crate::record::record(&crate::gate::read(path, 8 << 20)?)?;
                check(
                    old.as_array().is_some_and(|a| a.len() == 3) && old[0] == sample[0],
                    "pair_parent",
                )?;
                old[1]
                    .as_array_mut()
                    .ok_or("pair_previous")?
                    .extend(sample[1].as_array().ok_or("pair_row")?.iter().cloned());
                sample = old;
            }
            sample.as_array_mut().ok_or("pair_pack")?.push(r);
            Ok(sample)
        }
        _ => Err("pair_mode".into()),
    }
}

mod links;
pub(crate) use history::history_query;
pub(crate) use links::link_ledger;
use phase::events::recovery::{self, history};

pub(crate) fn proof_files() -> impl Iterator<Item = (&'static str, &'static [u8])> {
    rules::MODELS.into_iter()
}

pub(crate) fn replay(
    source: &[u8],
    run: u64,
    attempt: u64,
    v: &Value,
    rows: &[Value],
) -> Result<(Value, Vec<crate::plan::Trial>)> {
    let g = crate::record::record(source)?;
    let b = receipt::binding(&g, &hash(source), run, attempt)?;
    for (path, raw, why) in [
        (REVIEW_FILE, "review", "pair_review_version"),
        (GATHER_FILE, "gather", "gather_version"),
        (TRIAL_FILE, "paired", "review_pairs_version"),
        (FLIGHT_FILE, "flights", "flight_version"),
        (CLOSE_FILE, "close", "close_version"),
        (SCALE_FILE, "scale", "scale_version"),
        (SCATTER_FILE, "scatter", "scatter_version"),
        (fused::FILE, "fused", "fused_version"),
        (EPOCH_FILE, "epochs", "epoch_version"),
        (columns::FILE, "columns", "columns_version"),
    ] {
        check(
            g["files"].get(path).is_some() == v["raw"].get(raw).is_some(),
            why,
        )?;
    }
    check(
        g["files"].get(gather::trace::FILE).is_some() == v["raw"]["gather"].get("trace").is_some(),
        "gather_trace_version",
    )?;
    check(
        g["files"].get(SHORT_FILE).is_some() == v["raw"]["scatter"].get(2).is_some(),
        "scatter_short_version",
    )?;
    check(
        g["files"].get(TABLE_FILE).is_some() == v["raw"]["paired"].get(3).is_some(),
        "review_table_version",
    )?;
    check(
        g["files"].get(original::FILE).is_some() == original::present(&v["raw"]["scale"][0]),
        "original_version",
    )?;
    columns::version(&g, v)?;
    receipt::verify(&b, v)?;
    for row in receipt::samples(&b)[1].as_array().ok_or("pair_rows")? {
        check(
            rows.iter().filter(|&r| r == row).count() == 1,
            "pair_missing_observation",
        )?;
    }
    Ok((
        receipt::page(v, &hash(&serde_json::to_vec(v)?))?,
        trials::extract(v)?,
    ))
}
