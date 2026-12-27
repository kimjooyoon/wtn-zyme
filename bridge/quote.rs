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

fn execute_quote(root: &str, input: &str, single: bool) -> Result<ExitCode, ()> {
    let names: Vec<_> = input.split('\n').take(slots::MAX + 1).collect();
    let plan = slots::compile(names.iter().copied()).map_err(|_| ())?;
    if single && names.len() != 1 {
        return Err(());
    }
    let mut orders = lines::Store::<deals::Ledger>::with_keys(
        &format!("{root}/market.deals"),
        Default::default(),
    );
    let mut demands = lines::Store::<needs::Document>::with_keys(
        &format!("{root}/market.needs"),
        Default::default(),
    );
    let (ledger, document) = if single {
        let doc = demands.read().map_err(|_| ())?;
        (orders.read().map_err(|_| ())?, doc)
    } else {
        (
            orders.read().map_err(|_| ())?,
            demands.read().map_err(|_| ())?,
        )
    };
    let mut sellers = market::SellerChecks::new(ledger);
    let mut packet = Packet(Vec::new());
    let mut emitted = vec![None; plan.uses.len()];
    let mut status = ExitCode::SUCCESS;
    for id in plan.order {
        let i = usize::from(id);
        if let Some(range) = emitted[i].clone() {
            let range: std::ops::Range<usize> = range;
            if range.len() > ANSWERS - packet.0.len() {
                return Err(());
            }
            packet.0.extend_from_within(range);
            continue;
        }
        let name = names[usize::from(plan.first[i])];
        match market::quote_with(document, &mut sellers, name) {
            Ok(reply) => {
                let start = packet.0.len();
                write_answer(&mut packet, &reply).map_err(|_| ())?;
                if plan.uses[i] > 1 {
                    emitted[i] = Some(start..packet.0.len());
                }
            }
            Err(error) => {
                write_answer(&mut packet, &lines::fault(&error)).map_err(|_| ())?;
                if single {
                    status = ExitCode::FAILURE;
                }
            }
        }
    }
    io::stdout().lock().write_all(&packet.0).map_err(|_| ())?;
    Ok(status)
}

fn quote_program() -> Result<ExitCode, ()> {
    let mut args = std::env::args().skip(1);
    let (Some(root), Some(op), Some(arg), None) =
        (args.next(), args.next(), args.next(), args.next())
    else {
        return Err(());
    };
    if op != "quote" || root.is_empty() || root.ends_with(".needs") {
        return Err(());
    }
    if arg != "-" {
        return execute_quote(&root, &arg, true);
    }
    const LIMIT: usize = slots::MAX * (slots::WIDTH + 1);
    let mut data = String::new();
    io::stdin()
        .lock()
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut data)
        .map_err(|_| ())?;
    if data.len() > LIMIT {
        return Err(());
    }
    execute_quote(&root, data.strip_suffix('\n').unwrap_or(&data), false)
}

fn main() -> ExitCode {
    quote_program().unwrap_or(ExitCode::from(2))
}
