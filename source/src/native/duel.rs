use super::{Session, pipe};
use crate::{Result, Value, hash, json};
use launch::write;
use std::{
    fs,
    path::{Path, PathBuf},
};

mod boundaries;
mod choice;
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
mod race;
mod receipt;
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
pub(crate) const OPTIONAL_PROOFS: [(&str, (&str, &[u8])); 9] = [
    (REVIEW_FILE, REVIEW_PROOF),
    (GATHER_FILE, GATHER_PROOF),
    (FLIGHT_FILE, FLIGHT_PROOF),
    (CLOSE_FILE, CLOSE_PROOF),
    (SCALE_FILE, scale::PROOF),
    (SCATTER_FILE, scatter::PROOF),
    (TABLE_FILE, review::tickets::PROOF),
    (fused::FILE, fused::PROOF),
    (EPOCH_FILE, epochs::PROOF),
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
const PAIRS: usize = 31;
const WARM: usize = 3;
const SUBJECTS: [(usize, u16); 2] = [(512, 0), (683, 97)];
const VARIANTS: [u8; 4] = [70, 72, 71, 73];
type Row = [u64; 6];

fn check(ok: bool, reason: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(reason.into()) }
}

fn path(key: &str) -> Result<PathBuf> {
    let path = PathBuf::from(std::env::var_os(key).ok_or("pair_bin")?).canonicalize()?;
    check(path.is_file(), "pair_path")?;
    Ok(path)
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
    let build = scale::build::collect(base, [&zy, &meter])?;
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
    check(bins == [digests(&wt)?, digests(&zy)?], "pair_binary_change")?;
    check(monitor == digests(&meter)?, "pair_meter_changed")?;
    let mut raw = json!({"bins":bins,"rejected":rejected,"winners":winners,"samples":rows,"review":recovery,"gather":gather,
        "meter":["wait4_child_ns_B",monitor,probe],"paired":paired,"flights":flights,"close":close,
        "scale":[build,clocks,scaled],"scatter":scatter,"fused":fused,"epochs":epochs});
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
            receipt::issue(&binding, platform, &trial)
        }
        ("69", [file, previous @ ..]) if previous.len() <= 1 => {
            let r = crate::record::record(&crate::gate::read(file, 256 << 10)?)?;
            receipt::verify(&binding, &r)?;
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

pub(crate) fn link_ledger(g: &mut crate::Graph, node: &str) {
    for (id, file) in [
        (REVIEW_ID, REVIEW_FILE),
        (GATHER_ID, GATHER_FILE),
        ("wtn-zyme#scatter_reads", SCATTER_FILE),
        ("wtn-zyme#wtn_snapshot_scatter", SCATTER_FILE),
        ("wtn-zyme#scatter_costs", SHORT_FILE),
        ("wtn-zyme#review_table", TABLE_FILE),
        ("wtn-zyme#review_table_costs", TABLE_FILE),
        ("wtn-zyme#commit_scatter", fused::FILE),
        ("wtn-zyme#wtn_commit_scatter", fused::FILE),
        ("wtn-zyme#commit_scatter_costs", fused::FILE),
        ("wtn-zyme#epoch_batch", EPOCH_FILE),
        ("wtn-zyme#epoch_costs", EPOCH_FILE),
    ] {
        if g.data.files.contains(file) {
            g.data.link(id, "observed_on", node);
            g.data.link(node, "measured_by", file);
        }
    }
    for path in [
        "ci/ledger-pairs.sh",
        "source/src/native/duel/scale.rs",
        "source/src/native/duel/scale/build.rs",
        "proof/ledger/scale.smt2",
        "proof/ledger/scatter.smt2",
        "proof/ledger/Tickets.smt2",
        "proof/ledger/fused.smt2",
        "proof/ledger/epochs.smt2",
        "source/src/native/duel/epochs/image.rs",
        "source/src/native/duel/epochs/fixture.rs",
        "source/src/native/duel/epochs/worker.rs",
        "src/isolate/batch.rs",
        "src/book/fused.rs",
        "src/agent/commit.rs",
        "src/book/post/input.rs",
        "bridge/src/native/matched/scatter/commit.rs",
        "source/src/native/duel/fused/run.rs",
        "source/src/native/duel/fused/controls.rs",
        "src/recovery/tickets.rs",
        "bridge/src/native/matched/scatter.rs",
        "src/book/scatter.rs",
        "bridge/src/native/matched.rs",
        "bridge/src/native/matched/fold/gather.rs",
        "src/book/held.rs",
        "source/src/native/duel.rs",
    ] {
        let file = format!("wtn-zyme/{path}");
        if g.data.files.contains(&file) {
            g.data.link(node, "measured_by", &file);
        }
    }
}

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
