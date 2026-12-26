use super::*;
use lines::Store;
use std::os::{fd::AsRawFd, unix::fs::MetadataExt};

const REQUEST: &[u8] = include_bytes!("../../../received.reuse.json");
const CASES: &[u8] = include_bytes!("../../../received.reuse.cases.json");
type Trial = (usize, Vec<usize>, Option<u64>, Option<u64>, bool);
type Answer = (u8, u64, String, u8, u64, u64, u64, u64, u64, String);

#[derive(Deserialize)]
struct Cases {
    trials: Vec<Trial>,
    batch: [usize; 3],
    credit: [u64; 5],
    payers: [usize; 3],
    expected: Value,
}

#[derive(Clone)]
struct Permit<'a> {
    who: &'a str,
    source: &'a str,
    targets: Vec<&'a str>,
    minimum: Option<u64>,
    floor: Option<u64>,
    call: u64,
}

struct Pending<'a> {
    request: Permit<'a>,
    files: [fs::File; 2],
    binding: String,
    reply: Answer,
}

fn binding(who: &str, wire: &[u8]) -> String {
    deals::hash(&[who.as_bytes(), &[0], wire].concat())
}

fn wrap19(data: &[u8]) -> Vec<u8> {
    let mut wire = wrap(data);
    wire[6] = 19;
    wire
}

impl Permit<'_> {
    fn packet(&self, seed: &Seed) -> Vec<u8> {
        let mut keys = vec![self.source];
        let mut slots = Vec::new();
        for &name in &self.targets {
            let slot = keys.iter().position(|&v| v == name).unwrap_or_else(|| {
                keys.push(name);
                keys.len() - 1
            });
            slots.push(u8::try_from(slot).unwrap());
        }
        let mut bytes = [hash(REQUEST), hash(&seed[0]), hash(&seed[1])].concat();
        bytes.extend((slots.len() as u16).to_le_bytes());
        bytes.extend((keys.len() as u16).to_le_bytes());
        for name in keys {
            bytes.extend(((name.len() as u16) | (u16::from(!name.is_ascii()) << 15)).to_le_bytes());
            bytes.extend(name.as_bytes());
        }
        bytes.extend(self.call.to_le_bytes());
        bytes.push(u8::from(self.minimum.is_some()) + 2 * u8::from(self.floor.is_some()));
        bytes.extend(self.minimum.unwrap_or_default().to_le_bytes());
        bytes.extend(self.floor.unwrap_or_default().to_le_bytes());
        bytes.push(0);
        bytes.extend(slots);
        wrap19(&bytes)
    }

    fn events(&self) -> String {
        let mut text = String::new();
        for &name in std::iter::once(&self.source).chain(self.targets.iter()) {
            assert!(!name.is_empty() && lines::events::name(name, 500).is_ok());
        }
        assert!(
            !self.who.is_empty()
                && self.who.is_ascii()
                && lines::events::name(self.who, 100).is_ok()
        );
        for key in &self.targets {
            writeln!(text, "reuse {key} {} {}", self.who, self.source).unwrap();
        }
        text
    }

    fn rpc(&self) -> Vec<u8> {
        let mut args = json!({"ids":self.targets,"source":self.source});
        if let Some(min) = self.minimum {
            args["min_total_earned"] = min.into();
        }
        if let Some(min) = self.floor {
            args["min_assigned_without_largest"] = min.into();
        }
        rpc([(self.call, "reuse_many", args)])
    }
}

fn identity(file: &fs::File, meta: fs::Metadata) -> bool {
    meta.is_file()
        && meta.nlink() == 1
        && meta.mode() & 0o077 == 0
        && meta.len() <= 1 << 24
        && file
            .metadata()
            .is_ok_and(|old| old.dev() == meta.dev() && old.ino() == meta.ino())
}

fn attached(root: &Root, files: &[fs::File; 2]) -> bool {
    root.0
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_dir() && meta.mode() & 0o077 == 0)
        && files.iter().zip(NAMES).all(|(file, name)| {
            root.0
                .join(name)
                .symlink_metadata()
                .is_ok_and(|meta| identity(file, meta))
        })
}

impl<'a> Pending<'a> {
    fn prepare(
        market: &Market<'_>,
        role: usize,
        seed: &Seed,
        dir: &Root,
        request: Permit<'a>,
    ) -> Self {
        let wire = request.packet(seed);
        let binding = binding(request.who, &wire);
        let files = NAMES.map(|name| {
            fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(dir.0.join(name))
                .unwrap()
        });
        assert!(attached(dir, &files));
        let raw = held(
            dir,
            &market.lab.program,
            &["3", &role.to_string(), "1"],
            &wire,
        );
        assert_eq!(&dir.read(), seed);
        assert!(attached(dir, &files));
        assert_eq!(raw[..4], ((raw.len() - 4) as u32).to_le_bytes());
        let reply: Answer = rmp_serde::from_slice(&raw[4..]).unwrap();
        assert_eq!(rmp_serde::to_vec(&reply).unwrap(), raw[4..]);
        assert_eq!(reply.0, 19);
        assert_eq!(reply.1, request.call);
        assert_eq!(reply.2, binding);
        assert!(reply.3 <= 1);
        assert_eq!(reply.3 == 1, reply.9.is_empty());
        Self {
            request,
            files,
            binding,
            reply,
        }
    }

    fn commit(self, root: &Root, seed: &Seed, allow: &Permit<'_>) -> Result<Vec<u8>, u8> {
        let request = self.request;
        let (_, id, decision, ready, gross, fee, earned, free, others, reason) = self.reply;
        if self.binding != binding(allow.who, &allow.packet(seed))
            || self.binding != binding(request.who, &request.packet(seed))
            || decision != self.binding
            || request.who != allow.who
        {
            return Err(18);
        }
        if !attached(root, &self.files) || &root.read() != seed {
            return Err(31);
        }
        let result = if ready == 1 {
            assert_eq!(gross - fee, earned + free);
            let writer = fs::OpenOptions::new()
                .read(true)
                .append(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(root.0.join(NAMES[1]))
                .map_err(|_| 31u8)?;
            if !identity(&self.files[1], writer.metadata().map_err(|_| 31u8)?) {
                return Err(31);
            }
            let mut db = Store::<deals::Ledger>::with_keys(
                &format!("/dev/fd/{}", writer.as_raw_fd()),
                root.0.join("keys"),
            )
            .with_only_marks();
            let revision = db
                .add_at(&request.events(), &deals::hash(&seed[1]))
                .map_err(|_| 11u8)?;
            if !attached(root, &self.files) {
                return Err(11);
            }
            let files = root.read();
            if files[0] != seed[0] || deals::hash(&files[1]) != revision {
                return Err(11);
            }
            let mut receipt = json!({"who":request.who,"status":"paid","ids":request.targets,"source":request.source,
                "gross":gross,"fee":fee,"net":gross-fee,"earned":earned,"free":free});
            if request.floor.is_some() {
                receipt["assigned_without_largest"] = others.into();
            }
            json!({"content":[],"structuredContent":receipt})
        } else {
            assert_eq!([gross, fee, earned, free, others], [0; 5]);
            if !attached(root, &self.files) || &root.read() != seed {
                return Err(31);
            }
            json!({"content":[{"type":"text","text":reason}],"isError":true})
        };
        let mut out =
            serde_json::to_vec(&json!({"id":id,"jsonrpc":"2.0","result":result})).unwrap();
        out.push(b'\n');
        Ok(out)
    }
}

include!("reuse_check/evidence.rs");
pub(super) struct Inputs<'a> {
    pub(super) data: &'a Trials,
    pub(super) fresh: &'a Seed,
    pub(super) archive: &'a Seed,
    pub(super) bulk: &'a Seed,
    pub(super) legacy: &'a str,
    pub(super) hits: &'a [Value],
    pub(super) pages: &'a [Value],
}

pub(super) struct Receipts {
    pub(super) evidence: Value,
    pub(super) posted: Seed,
    pub(super) archived: Seed,
    pub(super) batch: Seed,
}

pub(super) fn verify(market: &Market<'_>, input: Inputs<'_>) -> Receipts {
    let mut posted_files = None;
    let mut archived = None;
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    let actor = input.data.maker;
    let who = market.lab.actor(actor);
    let source = market.lab.host["order"][0].as_str().unwrap();
    let mut ids = vec![source];
    ids.extend(input.data.jobs.iter().map(String::as_str));
    ids.extend(["absent", input.legacy]);
    let mut evidence = Evidence::default();
    let mut faults = 0;
    for (i, (prior, targets, minimum, floor, paid)) in cases.trials.iter().enumerate() {
        let old = ids[*prior] == input.legacy;
        let seed = if old { input.archive } else { input.fresh };
        let allow = Permit {
            who,
            source: ids[*prior],
            targets: targets.iter().map(|&k| ids[k]).collect(),
            minimum: *minimum,
            floor: *floor,
            call: call(i),
        };
        if *paid && !old {
            for target in &allow.targets {
                assert!(input.hits.iter().any(|row| row["id"] == *target));
            }
        }
        let (outcome, files) = trial(market, seed, actor, &allow, *paid, &mut evidence);
        if i == 0 {
            for (key, value) in ["gross", "fee", "earned", "free", "assigned_without_largest"]
                .into_iter()
                .zip(cases.credit)
            {
                assert_eq!(outcome[key], value);
            }
            faults = guards(market, seed, actor, &allow);
            let posted = files;
            let list = allow
                .targets
                .iter()
                .map(|&key| (1, key))
                .collect::<Vec<_>>();
            let packet = frame(&posted, &list);
            let rpc = market.spec.request(&list, true);
            for buyer in cases.payers {
                let rows = compare_read(market, &posted, buyer, &packet, &rpc);
                assert_eq!(rows.len(), cases.payers.len());
                for (row, payer) in rows.iter().zip(cases.payers) {
                    let result = &row["result"];
                    let content = &result["structuredContent"];
                    if buyer == payer {
                        assert_eq!(content["value"], market.lab.host["order"][6]);
                    } else {
                        assert_eq!(result["isError"], true);
                        assert_eq!(content["refusal"], "not_paid");
                        assert!(content.get("value").is_none());
                        assert!(
                            !result
                                .to_string()
                                .contains(market.lab.host["order"][6].as_str().unwrap())
                        );
                    }
                }
                evidence.reads += rows.len();
            }
            trial(market, &posted, actor, &allow, false, &mut evidence);
            let task = Search {
                role: actor,
                source,
                opts: input.data.default,
                cursor: "",
            };
            let mut after = super::Evidence::default();
            let pages = task.compare(market, &posted, &mut after, false);
            assert_eq!(pages.len(), 1);
            assert_eq!(pages[0]["structuredContent"]["items"], json!([]));
            evidence.reads += after.pages;
            evidence.hashes.extend(after.records);
            posted_files = Some(posted);
        } else if *paid && old {
            assert!(archived.replace(files).is_none());
        }
    }
    let [count, minimum, floor] = cases.batch;
    let selected: Vec<_> = input
        .pages
        .iter()
        .skip(1)
        .take(count)
        .map(|r| r["structuredContent"]["ids"][0].as_str().unwrap())
        .collect();
    assert_eq!(selected.len(), 64);
    let mut batch = Permit {
        who,
        source,
        targets: selected,
        minimum: Some(minimum as u64),
        floor: Some(floor as u64),
        call: call(cases.trials.len()),
    };
    let (value, batch_files) = trial(market, input.bulk, actor, &batch, true, &mut evidence);
    assert_eq!(value["earned"], minimum);
    assert_eq!(value["assigned_without_largest"], floor);
    batch.floor = Some(floor as u64 + 1);
    trial(market, input.bulk, actor, &batch, false, &mut evidence);
    let record = json!({"paid":evidence.paid,"denied":evidence.denied,"entries":evidence.entries,
        "reads":evidence.reads,"bytes":evidence.bytes,"faults":faults,"sha256":deals::hash(&serde_json::to_vec(&evidence.hashes).unwrap())});
    assert_eq!(record, cases.expected);
    Receipts {
        evidence: record,
        posted: posted_files.unwrap(),
        archived: archived.unwrap(),
        batch: batch_files,
    }
}
