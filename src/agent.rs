use crate::{
    R, Session,
    library::{Bank, hash},
};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(super) enum Reply {
    Json(Value),
    Events(Vec<u8>, Vec<[usize; 3]>),
    WriteRows(usize, Vec<crate::book::series::Word>),
    Window(usize, Vec<u8>),
}

impl serde::Serialize for Reply {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Json(value) => value.serialize(serializer),
            Self::Events(bytes, offsets) => (46u8, bytes, offsets).serialize(serializer),
            Self::WriteRows(bytes, rows) => {
                (64u8, (rows.len(), 0, 0, bytes, bytes), rows).serialize(serializer)
            }
            Self::Window(offset, bytes) => (58u8, offset, bytes).serialize(serializer),
        }
    }
}

struct Store {
    dir: PathBuf,
    revision: String,
}
fn snapshot(dir: &Path) -> R<Value> {
    let file = match File::open(dir.join("0")) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!([])),
        _ => return Err((11, 0)),
    };
    let mut data = vec![];
    file.take(1 << 23)
        .read_to_end(&mut data)
        .map_err(|_| (11, 0))?;
    if data.len() >= 1 << 23 {
        return Err((4, 0));
    }
    serde_json::from_slice(&data).map_err(|_| (31, 0))
}
impl Store {
    fn save(&mut self, bank: &Bank) -> R<()> {
        let dir = &self.dir;
        fs::create_dir_all(dir).map_err(|_| (11, 0))?;
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("1"))
            .map_err(|_| (11, 0))?;
        lock.try_lock().map_err(|_| (19, 0))?;
        if hash(&snapshot(dir)?) != self.revision {
            return Err((19, 0));
        }
        let data = bank.snapshot();
        let tmp = dir.join(format!("2.{}", std::process::id()));
        let mut f = File::create_new(&tmp).map_err(|_| (11, 0))?;
        if f.write_all(&serde_json::to_vec(&data).unwrap())
            .and_then(|_| f.sync_all())
            .and_then(|_| fs::rename(&tmp, dir.join("0")))
            .is_err()
        {
            let _ = fs::remove_file(tmp);
            return Err((11, 0));
        }
        self.revision = hash(&data);
        Ok(())
    }
}
mod context;
mod work;
pub(crate) fn queue_path() -> Option<std::path::PathBuf> {
    work::Work::local().root.map(|dir| dir.join("queue-v1"))
}

pub struct Agent {
    work: Option<Box<work::Work>>,
    context: Option<Box<context::Context>>,
    pub(crate) session: Session,
    bank: Bank,
    store: Option<Store>,
    certified: bool,
    delivery: Option<Box<crate::checks::delivery::Stream>>,
}
impl Agent {
    pub const TRIAL_FRAME_BYTES: [usize; 2] = [8192, 65536];
    pub const TRIAL_FRAME_KEY: &'static str = "io.github.kimjooyoon/trialFrames";
    pub const fn trial_frames() -> [usize; 3] {
        let [limit, ceiling] = Self::TRIAL_FRAME_BYTES;
        [1, limit, ceiling]
    }

    pub fn open(dir: Option<&Path>) -> R<Self> {
        let mut bank = Bank::standard()?;
        let store = if let Some(dir) = dir {
            let data = snapshot(dir)?;
            bank.restore(&data)?;
            if data != bank.snapshot() {
                return Err((31, 0));
            }
            Some(Store {
                dir: dir.into(),
                revision: hash(&data),
            })
        } else {
            None
        };
        Ok(Self {
            bank,
            store,
            work: None,
            context: None,
            certified: false,
            delivery: None,
            session: Session::default(),
        })
    }
    pub fn managed() -> R<Self> {
        let mut agent = Self::open(None)?;
        agent.work = Some(Box::new(work::Work::local()));
        Ok(agent)
    }
    pub fn build_stats(&self) -> [u64; 10] {
        self.session.daemon.stats()
    }
    pub fn certified() -> R<Self> {
        let mut a = Self::open(None)?;
        a.certified = true;
        Ok(a)
    }
    fn activate(&mut self, frame: &Value) -> R<crate::flow::Flow> {
        let [op, key, package, chain] = crate::library::array(frame, 0)? else {
            return Err((27, 0));
        };
        if op != 49 || !self.certified || *key != hash(package) {
            return Err((31, 0));
        }
        let entries = crate::library::array(chain, 3)?;
        let next = crate::extension::restore(entries, &mut self.session.daemon)?;
        let f = crate::flow::Flow::registered(&next, key, package)?;
        let mut merged = self.bank.clone();
        merged.restore(&next.snapshot())?;
        self.commit(merged)?;
        Ok(f)
    }
    pub fn pinned_flow(pin: &str, frame: &Value) -> R<crate::flow::Flow> {
        if hash(frame) != pin {
            return Err((31, 0));
        }
        Self::certified()?.activate(frame)
    }
    fn commit(&mut self, next: Bank) -> R<()> {
        if let Some(store) = &mut self.store {
            store.save(&next)?
        }
        self.bank = next;
        Ok(())
    }
    pub fn request(&mut self, frame: &Value) -> R<Value> {
        match self.dispatch(frame)? {
            Reply::Json(value) => Ok(value),
            events => serde_json::to_value(events).map_err(|_| (13, 0)),
        }
    }
    pub fn respond(&mut self, frame: R<Value>) -> impl serde::Serialize + use<> {
        self.response(frame)
    }
    pub fn respond_json(&mut self, bytes: &[u8]) -> impl serde::Serialize + use<> {
        crate::book::series::wire(bytes)
            .unwrap_or_else(|| self.response(serde_json::from_slice(bytes).map_err(|_| (13, 0))))
    }
    fn response(&mut self, frame: R<Value>) -> Reply {
        frame
            .and_then(|f| self.dispatch(&f))
            .unwrap_or_else(|(e, i)| Reply::Json(json!([-1, e, i])))
    }
    fn dispatch(&mut self, frame: &Value) -> R<Reply> {
        let a = frame.as_array().ok_or((12, 0))?;
        let result = match a.as_slice() {
            [op, ..] if self.certified && (op == 16 || op == 21) => Err((26, 0)),
            [op, job, def] if op == 47 && self.certified => {
                crate::extension::extend(&mut self.bank, &mut self.session.daemon, job, def)
            }
            [op, job, seed, ns, ops, limit] if op == 48 && self.certified => {
                crate::extension::evolve(
                    &mut self.bank,
                    &mut self.session.daemon,
                    job,
                    seed,
                    ns,
                    ops,
                    limit,
                )
            }
            [op, key, _, _] if op == 49 && self.certified => {
                self.activate(frame)?;
                Ok(json!([49, key, hash(frame)]))
            }
            [] => Ok(json!([
                255,
                4,
                serde_json::from_str::<Value>(include_str!("../protocol.json")).unwrap()
            ])),
            [op] if op == 8 => Ok(json!([
                8,
                serde_json::from_str::<Value>(include_str!("../abi.json")).unwrap()
            ])),
            [op] if op == 10 => {
                let rows: Vec<_> = (1..=66)
                    .filter_map(|n| {
                        crate::link::ports(n)
                            .map(|(args, out)| json!([n, args, out, crate::link::bits(n)]))
                    })
                    .collect();
                Ok(json!([10, rows]))
            }
            [op, job] if op == 11 => self.bank.frontier(job),
            [op, def] if op == 16 => {
                let mut next = self.bank.clone();
                let key = next.insert(def.clone())?;
                self.commit(next)?;
                Ok(json!([16, key]))
            }
            [op, args, out, bits, rest @ ..] if op == 17 && rest.len() <= 1 => {
                self.bank.find(args, out, bits, rest.first())
            }
            [op, id] if op == 18 => self.bank.inspect(id),
            [op, job] if op == 19 => {
                let p = self.bank.product(job)?;
                Ok(json!([
                    19,
                    p.src,
                    p.plan.arity(),
                    p.plan.reads(),
                    p.plan.effects(),
                    p.lock
                ]))
            }
            [op, job] if op == 20 => self.bank.pack(job),
            [op, expected, bundle] if op == 21 => {
                let (bank, p) = self.bank.verify(expected, bundle)?;
                self.commit(bank)?;
                Ok(json!([21, p.src, p.lock]))
            }
            [op, job] if op == 22 => {
                let p = self.bank.product(job)?;
                self.session.load(&p.src)
            }
            [op, job, args] if op == 23 => {
                let product = self.bank.product(job)?;
                let values = crate::library::array(args, 2)?;
                if values.len() != product.plan.arity() {
                    return Err((25, values.len()));
                }
                let mut closed = product.spec;
                for cell in closed[3].as_array_mut().unwrap() {
                    if cell[0] == 10 {
                        let slot = cell[1].as_u64().unwrap() as usize;
                        *cell = json!([1, values[slot].as_u64().ok_or((25, slot))?])
                    }
                }
                let p = self.bank.product(&closed)?;
                Ok(json!([23, p.src, p.plan.reads(), p.plan.effects(), p.lock]))
            }
            [op, cases, nums, ops, budget] if op == 24 => {
                crate::synthesis::infer(&self.bank, cases, nums, ops, budget)
            }
            [op] if op == 25 => {
                if let Some(s) = &self.store {
                    let refreshed = Self::open(Some(&s.dir))?;
                    self.bank = refreshed.bank;
                    self.store = refreshed.store;
                }
                Ok(json!([25, self.bank.len()]))
            }
            [op, l, r] if op == 27 => {
                let a = crate::compile(&crate::session::bytes(l)?)?;
                let b = crate::compile(&crate::session::bytes(r)?)?;
                Ok(json!([27, a.arity(), a.comparison(&b)?]))
            }
            [op, current, baseline] if op == 55 => crate::actions::cost::rank(current, baseline),
            [op, scope] if op == 70 => crate::checks::delivery::lookup(scope),
            [op, args @ ..] if op == 69 => {
                crate::checks::delivery::Stream::step(&mut self.delivery, args)
            }
            [op, data] if op == 68 => crate::checks::delivery::profile(data),
            [op] if op == 67 => Ok(json!([19, crate::checks::delivery::job()])),
            [op, size, rows] if op == 67 => crate::checks::delivery::route(size, rows),
            [op, req, page] if op == 66 => crate::checks::delivery::check(req, page),
            [op] if op == 65 => Ok(json!([19, crate::checks::supply::job()])),
            [op, args @ ..] if op == 65 => crate::checks::supply::review(args),
            [op, kind, rows] if op == 64 && kind == 3 => crate::book::series::plan(rows),
            [op, kind, queries] if op == 64 => crate::book::post::plan_reads(kind, queries),
            [op, mode, rev, writes, reads] if op == 64 && mode == 79 => {
                crate::book::post::preview(rev, writes, reads, &Value::Null)
            }
            [op, mode, rev, writes, reads, grant] if op == 64 && mode == 79 => {
                crate::book::post::preview(rev, writes, reads, grant)
            }
            [op, mode, rev, rows, queries] if op == 64 => {
                crate::book::post::lower(mode, rev, rows, queries, None)
            }
            [op, mode, rev, job, inputs, queries] if op == 64 => {
                let product = self.bank.product(job)?;
                crate::book::post::lower(mode, rev, inputs, queries, Some(&product.plan))
            }
            [op, events, queries] if op == 57 => crate::book::held::run(events, queries, None),
            [op, job, inputs, queries] if op == 57 => {
                let product = self.bank.product(job)?;
                crate::book::held::run(inputs, queries, Some(&product.plan))
            }
            [op, rest @ ..] if op == 62 => crate::checks::run(rest),
            [op, rest @ ..] if op == 60 => self.project(rest),
            [op, rest @ ..] if op == 56 || op == 59 || op == 63 => {
                let name = if op == 56 {
                    "find"
                } else if op == 59 {
                    "impact"
                } else {
                    "task"
                };
                let mut q = json!({"call":name});
                match rest {
                    [] => {}
                    [args] | [args, _] if args.is_array() => {
                        q["args"] = args.clone();
                        if let Some(cap) = rest.get(1) {
                            if !cap.is_u64() {
                                return Err((27, 2));
                            }
                            q["tokens"] = cap.clone();
                        }
                    }
                    _ => return Err((27, 1)),
                }
                Ok(json!([op, self.tool(&q)]))
            }
            [op, q] if op == 52 => Ok(json!([52, self.tool(q)])),
            [op] if op == 52 => Ok(json!([52, self.tool(&json!({}))])),
            [op] if op == 51 => Catalog::get()?.shape(),
            [op, id] if op == 51 && id == crate::book::tape::ID => Ok(crate::book::tape::shape()),
            [op] if op == 28 => Ok(Catalog::get()?.index.clone()),
            [op, i] if op == 29 => {
                let idx = crate::library::byte(i, 1)? as usize;
                Catalog::get()?.bundles.get(idx).cloned().ok_or((28, idx))
            }
            [op] if op == 30 => Ok(json!([30, crate::actions::ops()])),
            [op, mode] if op == 30 && (mode == 1 || mode == 2 || mode == 3) => {
                let key = if mode == 2 { "checks" } else { "job" };
                let spec = &crate::actions::ops()[32][3][key];
                let code = Bank::default().product(spec)?.src;
                Ok(if mode == 1 {
                    json!([30, code, []])
                } else {
                    json!([30, code, [], mode])
                })
            }
            [op, src, args] if op == 30 => crate::actions::emit(src, args, false),
            [op, src, args, mode] if op == 30 && mode == 2 => crate::actions::emit(src, args, true),
            [op, src, args, mode] if op == 30 && mode == 3 => crate::actions::main_flow(src, args),
            [op, frames] if op == 31 => crate::trace::replay(frames, None),
            [op, frames, digest] if op == 32 => crate::trace::replay(frames, Some(digest)),
            [op, cases, nums, ops, budget] if op == 33 => {
                crate::synthesis::report(&self.bank, cases, nums, ops, budget)
            }
            [op, src, args, observed] if op == 34 => {
                let p = crate::compile(&crate::session::bytes(src)?)?;
                let inputs = crate::session::numbers(args, p.arity())?;
                Ok(p.trace(&inputs, crate::library::array(observed, 3)?))
            }
            [op, seed, checks, nums, ops, budget] if op == 35 => {
                crate::synthesis::refine(&self.bank, seed, checks, nums, ops, budget)
            }
            [op, src, seed, constants, ops, limit] if op == 37 => {
                crate::refinement::run(src, seed, constants, ops, limit)
            }
            [op, events] if op == 38 => crate::book::run::<64, false>(events),
            [op, id, events] if op == 38 => match crate::library::byte(id, 1)? {
                6 => crate::book::run::<64, true>(events),
                7 => crate::book::run::<0, true>(events),
                _ => Err((27, 1)),
            },
            [op, spec, id] if op == 50 => crate::flow::Flow::emit_image(&self.bank, spec, id),
            [op, spec] if op == 39 => crate::flow::Flow::bind(&self.bank, spec),
            [op, key, package, id, rows] if op == 40 => crate::flow::Flow::apply(
                self.certified.then_some(&self.bank),
                key,
                package,
                id,
                rows,
            ),
            [op, spec, rows] if op == 41 => crate::flow::Flow::call(&self.bank, spec, rows),
            [op, spec, rows, objective] if op == 42 || op == 43 => {
                crate::flow::Flow::tune(&self.bank, spec, rows, objective, op == 43)
            }
            [op, graph] if op == 58 => Ok(crate::target::Pattern::compile(graph, None)?.summary()),
            [op, pin, graph, query] if op == 58 => {
                if let Some([kind, expected]) = query.as_array().map(Vec::as_slice)
                    && kind == 3
                {
                    return crate::target::Pattern::replay(graph, pin, expected);
                }
                return crate::target::Pattern::compile(graph, Some(pin))?.read(query, 1 << 20);
            }
            [op, id] if op == 61 && id.is_u64() => self.export_events(id),
            [op, rest @ ..] if op == 61 => crate::target::pack(rest),
            [op] if op == 44 => Ok(json!([44, crate::target::table()])),
            [op, src] if op == 45 => return crate::target::lower(src, None),
            [op, key, src, args] if op == 46 => {
                return crate::target::lower(src, Some((key, args)));
            }
            _ => self.session.request(frame),
        };
        result.map(Reply::Json)
    }
}

mod packed;

struct Catalog {
    jobs: Vec<packed::Job>,
    index: Value,
    bundles: Vec<Value>,
}

impl Catalog {
    fn load() -> R<Self> {
        let mut bank = Bank::standard()?;
        let parse = |s| serde_json::from_str::<Vec<Value>>(s).map_err(|_| (27, 0));
        for def in parse(include_str!("../ecosystem/modules.json"))? {
            bank.insert(def)?;
        }
        let protocol: Value = serde_json::from_str(include_str!("../ecosystem/protocol.json"))
            .map_err(|_| (27, 0))?;
        let mut index = vec![];
        let mut bundles = vec![];
        let mut jobs = vec![];
        for (i, job) in parse(include_str!("../ecosystem/jobs.json"))?
            .iter()
            .enumerate()
        {
            let bundle = bank.pack(job)?;
            let (_, p) = bank.verify(&bundle[1], &bundle[2])?;
            let sig = &protocol["numeric"][i];
            if sig[0] != i
                || sig[2].as_array().map(Vec::len) != Some(p.plan.arity())
                || sig[3].as_array().map(Vec::len) != Some(p.plan.graph.roots.len())
            {
                return Err((27, i));
            }
            index.push(json!([
                i,
                bundle[1],
                p.plan.arity(),
                p.plan.reads(),
                p.plan.effects(),
                sig
            ]));
            jobs.push(packed::Job::new(i, p.plan, &sig[4])?);
            bundles.push(bundle);
        }
        Ok(Self {
            index: json!([28, index, protocol["domains"]]),
            bundles,
            jobs,
        })
    }

    fn get() -> R<&'static Self> {
        static CATALOG: std::sync::OnceLock<R<Catalog>> = std::sync::OnceLock::new();
        CATALOG.get_or_init(Self::load).as_ref().map_err(|e| *e)
    }
}
