use super::{catalog, observe};
use crate::{BTreeMap, BTreeSet, Graph, Result, Value, hash, json};
use sha2::{Digest, Sha256};
use wtn_zyme::Agent;

mod authority;
mod concurrent;
mod continuity;
mod lookup;
mod original;
mod reconnect;
mod scope;
pub(super) use scope::facts;
pub(crate) use scope::{attach, rows};

pub(crate) fn column_cases() -> impl Iterator<Item = (&'static str, &'static str, Value, Value)> {
    continuity::cases()
        .into_iter()
        .chain(authority::cases())
        .chain(lookup::cases())
        .filter(|p| {
            !p.id.starts_with("wtn-zyme#recovery_step.")
                && !p.id.starts_with("wtn-zyme#reader_isolation.")
        })
        .map(|p| {
            let expected = p.expected();
            (p.id, p.op, p.args, expected)
        })
}

struct Probe {
    id: &'static str,
    op: &'static str,
    args: Value,
    want: Value,
}

const DIR: &str = "wtn-zyme/source/src/plan/fixtures/";

fn locations(data: &mut crate::Data, file: &str, stream: proc_macro2::TokenStream) {
    use proc_macro2::{Delimiter, TokenTree};
    let mut candidate = false;
    for token in stream {
        if let TokenTree::Group(group) = &token {
            if candidate
                && group.delimiter() == Delimiter::Parenthesis
                && let Some(TokenTree::Literal(literal)) = group.stream().into_iter().next()
                && let Ok(text) = syn::parse_str::<syn::LitStr>(&literal.to_string())
                && catalog().items.contains_key(&text.value())
            {
                let span = literal.span();
                let id = text.value();
                data.link(&id, "fixture", file);
                data.defs.entry(id).or_default().insert((
                    file.to_owned(),
                    span.start().line,
                    span.end().line,
                ));
            }
            locations(data, file, group.stream());
        }
        candidate = matches!(token,TokenTree::Ident(ref name) if name=="probe" || name=="Task");
    }
}

pub(super) fn index(g: &mut Graph) {
    let c = catalog();
    let root = &c.anchor;
    for (file, body) in g
        .files
        .range(DIR.to_owned()..)
        .take_while(|(file, _)| file.starts_with(DIR))
    {
        if !file.ends_with(".rs") {
            continue;
        }
        g.data.link(root, "checked_by", file);
        if let Ok(stream) = body.text.parse() {
            locations(&mut g.data, file, stream);
        } else {
            g.data.fault(root, "fixture", file);
        }
    }
}

fn require(ok: bool, task: &str, reason: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(format!("fixture/{task}/{reason}").into())
    }
}

impl Probe {
    fn expected(&self) -> Value {
        if self.id.starts_with("wtn-zyme#recovery_step.") {
            self.want.clone()
        } else {
            json!([{"preview":self.want,"dispatch":false,"authority":"none"}])
        }
    }

    fn check(&self, g: &Graph, at: usize) -> Result<(Vec<u8>, Vec<u8>)> {
        let row = g
            .bound_task(self.id)
            .ok_or_else(|| format!("unbound/{}", self.id))?;
        require(row[2] == self.op && self.args.is_array(), self.op, "route")?;
        let expected = self.expected();
        let request = serde_json::to_vec(&(71, [(&self.op, &self.args)]))?;
        let reply =
            Agent::stream_bundle(&request).ok_or_else(|| format!("bundle/{}/{at}", self.op))?;
        let oracle = serde_json::to_vec(&(71, 1, [&expected]))?;
        if reply != oracle {
            return Err(
                format!("oracle/{}/{at}/{}/{}", self.op, hash(&oracle), hash(&reply)).into(),
            );
        }
        let output = Agent::preview_task(&row[2], &self.args).map_err(|_| "preview")?;
        require(output == expected, self.op, "result")?;
        Ok((request, reply))
    }
}

pub fn execute(g: &Graph) -> Result<Value> {
    require(observe::pins(g)? == 0, "pins", "mismatch")?;
    require(
        g.files.contains_key("wtn-zyme/source/src/plan/fixtures.rs"),
        "graph",
        "stale",
    )?;
    let c = catalog();
    let mut by_id: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut seals = Sha256::new();
    let mut total = 0usize;
    let mut max = [0; 2];
    let mut trials = vec![];
    for (label, generate) in [
        ("continuity", continuity::cases as fn() -> Vec<Probe>),
        ("authority", authority::cases),
        ("lookup", lookup::cases),
    ] {
        let probes = generate();
        let mut ids = BTreeSet::new();
        let mut failures = 0;
        for (i, p) in probes.iter().enumerate() {
            let (request, reply) = match p.check(g, i) {
                Ok(v) => v,
                Err(error) => {
                    if failures < 6 {
                        eprintln!("{}", json!(["reject", label, i, error.to_string()]));
                    }
                    failures += 1;
                    continue;
                }
            };
            let id = p.id;
            let entry = by_id.entry(id).or_default();
            if entry.is_empty() {
                require(g.tests_for(id).next().is_some(), id, "test")?;
                {
                    let dest = format!("{DIR}{label}");
                    let edge = (id.to_owned(), "fixture".to_string(), dest.clone());
                    require(
                        g.data.edges.range(edge..).next().is_some_and(|(a, r, b)| {
                            a == id
                                && r == "fixture"
                                && b.strip_prefix(&dest)
                                    .is_some_and(|s| s == ".rs" || s.starts_with('/'))
                        }),
                        id,
                        "edge",
                    )?;
                }
            }
            let fingerprint = hash(&request);
            require(entry.insert(fingerprint.clone()), id, "duplicate")?;
            ids.insert(id);
            total += 1;
            max[0] = max[0].max(request.len());
            max[1] = max[1].max(reply.len());
            seals.update(serde_json::to_vec(&(id, fingerprint, hash(&reply)))?);
        }
        require(failures == 0, label, &format!("rejected/{failures}"))?;
        trials.push(json!([label, ids.len(), probes.len()]));
    }
    let ids: BTreeSet<_> = by_id.keys().copied().collect();
    let first = super::batch::select(|_| false, |_| true);
    require(
        first
            .ranks
            .iter()
            .all(|&i| ids.contains(c.order[i].as_str())),
        "batch",
        "incomplete",
    )?;
    let counts: Vec<_> = c
        .order
        .iter()
        .enumerate()
        .filter_map(|(i, id)| by_id.get(id.as_str()).map(|v| [i + 1, v.len()]))
        .collect();
    let report = json!({"v":1,"kind":"synthetic","compares":["bundle.71","preview","independent_oracle"],
        "ids":ids.len(),"cases":total,"groups":trials,"by_rank":counts,"max_wire_B":max,
        "contract":c.anchor,"digest":hex::encode(seals.finalize()),"references":"required",
        "authority":[],"promote":false,"dispatch":false,"retry":false});
    Ok(json!({"suite":report,"overlap":concurrent::check()?}))
}
