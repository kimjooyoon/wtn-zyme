use std::io::Read;

const ANSWERS: usize = 1 << 20;

struct Packet(Vec<u8>);

impl Write for Packet {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > ANSWERS - self.0.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn stores(root: &str) -> (lines::Store<deals::Ledger>, lines::Store<needs::Document>) {
    let orders = lines::Store::<deals::Ledger>::with_keys(
        &format!("{root}/market.deals"),
        Default::default(),
    );
    let demands = lines::Store::<needs::Document>::with_keys(
        &format!("{root}/market.needs"),
        Default::default(),
    );
    (orders, demands)
}

fn execute_quote(
    root: &str,
    input: &str,
    single: bool,
    bound: Option<&lines::Value>,
    trace: Option<String>,
) -> Result<ExitCode, ()> {
    let names: Vec<_> = input.split('\n').take(slots::MAX + 1).collect();
    let plan = slots::compile(names.iter().copied()).map_err(|_| ())?;
    if single && names.len() != 1 {
        return Err(());
    }
    let (mut orders, mut demands) = stores(root);
    let (ledger, document) = if let Some(pair) = bound {
        let (ledger, d) = orders.read_versioned().map_err(|_| ())?;
        let (doc, n) = demands.read_versioned().map_err(|_| ())?;
        let revisions = lines::json!([n, d]);
        if *pair != revisions {
            return Err(());
        }
        (ledger, doc)
    } else if single {
        let doc = demands.read().map_err(|_| ())?;
        (orders.read().map_err(|_| ())?, doc)
    } else {
        (
            orders.read().map_err(|_| ())?,
            demands.read().map_err(|_| ())?,
        )
    };
    let mut sellers = market::SellerChecks::new(ledger);
    let mut family = Family::default();
    let share = plan.first.len() >= slots::SHARE;
    let mut packet = Packet(Vec::new());
    let mut emitted = vec![None; plan.uses.len()];
    let mut status = ExitCode::SUCCESS;
    let mut path = Vec::<u8>::new();
    if trace.is_some() {
        path.reserve_exact(names.len());
    }
    for id in plan.order {
        let i = usize::from(id);
        if let Some(range) = emitted[i].clone() {
            let range: std::ops::Range<usize> = range;
            if range.len() > ANSWERS - packet.0.len() {
                return Err(());
            }
            packet.0.extend_from_within(range);
            if trace.is_some() {
                path.push(2);
            }
            continue;
        }
        let name = names[usize::from(plan.first[i])];
        let start = packet.0.len();
        let hits = family.hits;
        let answer = if share {
            family
                .resolve(document, ledger, &mut sellers, name)
                .map(|reply| write_answer(&mut packet, &reply))
        } else {
            market::quote_with(document, &mut sellers, name)
                .map(|reply| write_answer(&mut packet, &reply))
        };
        match answer {
            Ok(written) => {
                written.map_err(|_| ())?;
                if trace.is_some() {
                    path.push(u8::from(family.hits != hits));
                }
                if plan.uses[i] > 1 {
                    emitted[i] = Some(start..packet.0.len());
                }
            }
            Err(error) => {
                if trace.is_some() {
                    path.push(3);
                }
                write_answer(&mut packet, &lines::fault(&error)).map_err(|_| ())?;
                if single {
                    status = ExitCode::FAILURE;
                }
            }
        }
    }
    if let Some(pair) = bound
        && (orders.read_versioned().map_err(|_| ())?.1 != pair[1]
            || demands.read_versioned().map_err(|_| ())?.1 != pair[0])
    {
        return Err(());
    }
    if let Some(seal) = trace {
        let codes = lines::to_hex(
            &path
                .chunks(4)
                .map(|chunk| {
                    chunk
                        .iter()
                        .enumerate()
                        .fold(0u8, |byte, (i, v)| byte | (v << (2 * i)))
                })
                .collect::<Vec<_>>(),
        );
        let out = lines::json!([
            65,
            1,
            seal,
            path.len(),
            codes,
            [packet.0.len(), deals::hash(&packet.0)]
        ]);
        write_answer(&mut io::stdout().lock(), &out).map_err(|_| ())?;
    } else {
        io::stdout().lock().write_all(&packet.0).map_err(|_| ())?;
    }
    Ok(status)
}

#[derive(Default)]
struct Family<'a> {
    hits: u16,
    saved: Option<(&'a str, Option<u64>, market::QuoteTemplate)>,
    joined: String,
}

impl<'a> Family<'a> {
    fn resolve(
        &mut self,
        doc: &needs::Document,
        ledger: &deals::Ledger,
        sellers: &mut market::SellerChecks<'_>,
        name: &'a str,
    ) -> Result<lines::Value, String> {
        let hit = self.saved.as_ref().and_then(|(old, budget, plan)| {
            doc.get(name, |next, _| {
                next.name == name && next.budget == *budget && plan.accepts(doc, ledger, old, next)
            })
            .filter(|ok| *ok)
            .map(|_| plan)
        });
        let mut row = if let Some(plan) = hit {
            self.hits += 1;
            let (mut row, _) = plan.render(name, None, &mut self.joined);
            row["offers"] = self.joined.split('\n').collect::<Vec<_>>().into();
            row
        } else {
            let quote = market::Quote::plan_with(doc, sellers, name, None)?;
            self.saved = None;
            let row = quote.clone().render(name, false);
            if row["quote_id"].is_string()
                && serde_json::to_vec(&row).is_ok_and(|wire| wire.len() <= 8192)
                && let Ok(plan) = quote.template(name)
                && let Some(Some(budget)) = doc.get(name, |next, _| {
                    (next.name == name && plan.accepts(doc, ledger, name, next))
                        .then_some(next.budget)
                })
            {
                self.saved = Some((name, budget, plan));
            }
            row
        };
        row["buy"] = row["quote_id"]
            .as_str()
            .map(|id| format!("buy {name} if={id}"))
            .into();
        Ok(row)
    }
}

fn quote_program() -> Result<ExitCode, ()> {
    let mut args = std::env::args().skip(1);
    let (Some(root), Some(op), Some(arg), None) =
        (args.next(), args.next(), args.next(), args.next())
    else {
        return Err(());
    };
    if root.is_empty() || root.ends_with(".needs") {
        return Err(());
    }
    if op == "65" && arg == "0" {
        let (mut orders, mut demands) = stores(&root);
        let d = orders.read_versioned().map_err(|_| ())?.1;
        let n = demands.read_versioned().map_err(|_| ())?.1;
        write_answer(&mut io::stdout().lock(), &lines::json!([65, 0, [n, d]])).map_err(|_| ())?;
        return Ok(ExitCode::SUCCESS);
    }
    if op != "quote" && (op != "65" || !matches!(arg.as_str(), "-" | "1")) {
        return Err(());
    }
    if op == "quote" && arg != "-" {
        return execute_quote(&root, &arg, true, None, None);
    }
    let limit = if op == "65" {
        slots::FRAME
    } else {
        slots::MAX * (slots::WIDTH + 1)
    };
    let mut data = String::new();
    io::stdin()
        .lock()
        .take(limit as u64 + 1)
        .read_to_string(&mut data)
        .map_err(|_| ())?;
    if data.len() > limit {
        return Err(());
    }
    if op == "65" {
        let [opcode, mode, pair, code]: [lines::Value; 4] =
            serde_json::from_str(&data).map_err(|_| ())?;
        if opcode != 65 || mode != 4 {
            return Err(());
        }
        let names = slots::expand(&pair, &code).ok_or(())?;
        let trace = (arg == "1").then(|| {
            deals::hash(&serde_json::to_vec(&[&opcode, &mode, &pair, &code]).expect("finite frame"))
        });
        return execute_quote(&root, &names, false, Some(&pair), trace);
    }
    execute_quote(
        &root,
        data.strip_suffix('\n').unwrap_or(&data),
        false,
        None,
        None,
    )
}

fn main() -> ExitCode {
    quote_program().unwrap_or(ExitCode::from(2))
}
