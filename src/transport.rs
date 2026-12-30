use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{BufRead, Cursor, Read, Write},
    path::Path,
};
use wtn_zyme::{Agent, Fault, compile};
const MAX: usize = 1 << 24;
type R<T> = Result<T, Fault>;

fn decode(buf: &[u8]) -> R<Value> {
    let mut decoder = rmp_serde::Deserializer::new(Cursor::new(buf));
    decoder.set_max_depth(96);
    let packet = Value::deserialize(&mut decoder).map_err(|_| (13, 0))?;
    if decoder.position() != buf.len() as u64 {
        return Err((13, decoder.position() as usize));
    }
    Ok(packet)
}
fn packed(agent: &Agent, frame: &[u8]) -> R<(u8, Vec<u8>)> {
    let [0x93, 51, id @ 0..=127, rest @ ..] = frame else {
        return Err((13, 0));
    };
    Ok((*id, agent.packed(*id, binary(rest, 3)?)?))
}

fn binary(rest: &[u8], offset: usize) -> R<&[u8]> {
    let (len, data) = match rest {
        [0xc4, n, data @ ..] => (*n as usize, data),
        [0xc5, a, b, data @ ..] => (u16::from_be_bytes([*a, *b]) as usize, data),
        [0xc6, a, b, c, d, data @ ..] => (u32::from_be_bytes([*a, *b, *c, *d]) as usize, data),
        _ => return Err((13, offset)),
    };
    if data.len() != len {
        return Err((13, offset + rest.len() - data.len() + len.min(data.len())));
    }
    Ok(data)
}

enum Image {
    Id(u32),
    Data(Vec<u8>),
}

fn image(agent: &mut Agent, frame: &[u8]) -> R<Image> {
    if let [0x92, 53, 0xc4..=0xc6, ..] = frame {
        return agent.load_program(binary(&frame[2..], 2)?).map(Image::Id);
    }
    let (id, tail) = match &frame[2..] {
        [n @ 0..=127, tail @ ..] => (u32::from(*n), tail),
        [0xcc, n, tail @ ..] => (u32::from(*n), tail),
        [0xcd, a, b, tail @ ..] => (u16::from_be_bytes([*a, *b]).into(), tail),
        [0xce, a, b, c, d, tail @ ..] => (u32::from_be_bytes([*a, *b, *c, *d]), tail),
        _ => return Err((13, 2)),
    };
    let data = match frame[0] {
        0x92 if tail.is_empty() => agent.program_image(id)?,
        0x93 => agent.program_batch(id, binary(tail, frame.len() - tail.len())?)?,
        _ => return Err((13, 2)),
    };
    Ok(Image::Data(data))
}

fn ioerr(_: std::io::Error) -> Fault {
    (11, 0)
}

pub fn serve(
    mode: u8,
    certified: bool,
    path: Option<&String>,
    mut input: impl BufRead,
    mut out: impl Write,
) -> R<()> {
    let mut agent = if certified {
        Agent::certified()?
    } else {
        Agent::open(path.map(Path::new))?
    };
    let mut buf = Vec::new();
    while !input.fill_buf().map_err(ioerr)?.is_empty() {
        buf.clear();
        if mode != 1 {
            let n = (&mut input)
                .take(MAX as u64)
                .read_until(b'\n', &mut buf)
                .map_err(ioerr)?;
            if n == MAX {
                return Err((4, n));
            }
            if mode == 22 && !buf.starts_with(b"[71,[") {
                return Err((13, 0));
            }
            if mode == 0
                && let Some(bytes) =
                    Agent::stream_bundle(&buf).or_else(|| Agent::stream_columns(&buf))
            {
                out.write_all(&bytes).map_err(ioerr)?;
            } else {
                let reply = agent.respond_json(&buf);
                serde_json::to_writer(&mut out, &reply).map_err(|_| (11, 0))?;
            }
            out.write_all(b"\n").map_err(ioerr)?;
            out.flush().map_err(ioerr)?;
            continue;
        }
        let frame = {
            let mut len = [0; 4];
            input.read_exact(&mut len).map_err(|_| (9, 0))?;
            let n = u32::from_le_bytes(len) as usize;
            if n >= MAX {
                return Err((4, n));
            }
            buf.resize(n, 0);
            input.read_exact(&mut buf).map_err(|_| (9, n))?;
            if matches!(buf.as_slice(), [0x92 | 0x93, 53, ..]) {
                match image(&mut agent, &buf) {
                    Ok(Image::Id(id)) => {
                        let reply = rmp_serde::to_vec(&(53u8, id)).map_err(|_| (13, 0))?;
                        out.write_all(&(reply.len() as u32).to_le_bytes())
                            .map_err(ioerr)?;
                        out.write_all(&reply).map_err(ioerr)?;
                        out.flush().map_err(ioerr)?;
                        continue;
                    }
                    Ok(Image::Data(bytes)) => {
                        let n = bytes.len() as u32;
                        out.write_all(&(7 + n).to_le_bytes()).map_err(ioerr)?;
                        out.write_all(&[0x92, 53, 0xc6]).map_err(ioerr)?;
                        out.write_all(&n.to_be_bytes()).map_err(ioerr)?;
                        out.write_all(&bytes).map_err(ioerr)?;
                        out.flush().map_err(ioerr)?;
                        continue;
                    }
                    Err(error) => Err(error),
                }
            } else if buf.starts_with(&[0x93, 51]) {
                match packed(&agent, &buf) {
                    Ok((id, bytes)) => {
                        let n = bytes.len() as u32;
                        out.write_all(&(8 + n).to_le_bytes()).map_err(ioerr)?;
                        out.write_all(&[0x93, 51, id, 0xc6]).map_err(ioerr)?;
                        out.write_all(&n.to_be_bytes()).map_err(ioerr)?;
                        out.write_all(&bytes).map_err(ioerr)?;
                        out.flush().map_err(ioerr)?;
                        continue;
                    }
                    Err(error) => Err(error),
                }
            } else {
                decode(&buf)
            }
        };
        let reply = agent.respond(frame);
        let bytes = rmp_serde::to_vec(&reply).map_err(|_| (13, 0))?;
        out.write_all(&(bytes.len() as u32).to_le_bytes())
            .map_err(ioerr)?;
        out.write_all(&bytes).map_err(ioerr)?;
        out.flush().map_err(ioerr)?;
    }
    Ok(())
}

pub fn stream(path: &str, mut input: impl BufRead, mut out: impl Write) -> R<()> {
    let p = compile(&super::input(std::fs::File::open(path).map_err(ioerr)?)?)?;
    let mut k = p.kernel()?;
    let n = p.arity();
    if n == 0 {
        return Err((25, 0));
    }
    let m = k.width();
    let mut buf = vec![0u8; 8 * n];
    let mut args = vec![0u64; n * 64];
    let mut output = vec![0u64; m * 64];
    let mut bytes = vec![0u8; 8 * m * 64];
    let mut count = 0;
    loop {
        let chunk = input.fill_buf().map_err(ioerr)?;
        if chunk.is_empty() {
            break;
        }
        let available = (chunk.len() / (8 * n)).min(64);
        let rows = available.max(1);
        let src = if available == 0 {
            input.read_exact(&mut buf).map_err(|_| (9, count))?;
            &buf[..]
        } else {
            &chunk[..rows * n * 8]
        };
        let xs = &mut args[..rows * n];
        for (v, b) in xs.iter_mut().zip(src.as_chunks::<8>().0) {
            *v = u64::from_le_bytes(*b)
        }
        input.consume(available * n * 8);
        let status = k.batch(xs, &mut output[..rows * m]);
        let len = m * status.map_or_else(|(_, j)| j, |_| rows);
        let dst = &mut bytes[..8 * len];
        for (b, v) in dst.as_chunks_mut::<8>().0.iter_mut().zip(&output) {
            *b = v.to_le_bytes()
        }
        out.write_all(dst).map_err(ioerr)?;
        status.map_err(|(e, j)| (e, count + j))?;
        count += rows;
    }
    out.flush().map_err(ioerr)
}

pub fn flow(path: &str, image: bool, mut input: impl BufRead, mut out: impl Write) -> R<()> {
    use wtn_zyme::flow::{Flow, Row};
    let mut data = vec![];
    std::fs::File::open(path)
        .map_err(ioerr)?
        .take(MAX as u64)
        .read_to_end(&mut data)
        .map_err(ioerr)?;
    if data.len() >= MAX {
        return Err((4, MAX));
    }
    let (flow, id) = if image {
        Flow::load(&data)?
    } else {
        let frame: Value = serde_json::from_slice(&data).map_err(|_| (13, 0))?;
        let [key, package, id] = frame.as_array().ok_or((27, 0))?.as_slice() else {
            return Err((27, 0));
        };
        let flow = Flow::restore(key, package)?;
        let id = id
            .as_u64()
            .and_then(|x| u8::try_from(x).ok())
            .ok_or((26, 0))?;
        (flow, id)
    };
    drop(data);
    let mut buf = [0u8; 512];
    let width = flow.width();
    let rows = (0..).map_while(|i| {
        match input.fill_buf() {
            Ok([]) => return None,
            Ok(_) => (),
            Err(_) => return Some(Err((11, i))),
        }
        let bytes = &mut buf[..8 * width];
        if input.read_exact(bytes).is_err() {
            return Some(Err((9, i)));
        }
        let mut words = bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| u64::from_le_bytes(*b));
        Some(Ok(if width == 4 {
            Row::Event(std::array::from_fn(|_| words.next().unwrap()))
        } else {
            Row::Wide(words.collect())
        }))
    });
    let mut write = |x: u64| out.write_all(&x.to_le_bytes()).map_err(ioerr);
    let result = flow.execute(id, rows, |i, event, words| {
        write(i as u64)?;
        if let Some(e) = event {
            for n in e {
                write(n)?
            }
        }
        for &x in words {
            write(x)?
        }
        Ok(())
    })?;
    for x in [
        u64::MAX,
        result.consumed as u64,
        result.emitted as u64,
        result.state.len() as u64,
        result.last.len() as u64,
    ]
    .into_iter()
    .chain(result.state)
    .chain(result.last)
    {
        write(x)?
    }
    out.flush().map_err(ioerr)
}

pub(crate) fn history(args: &[String], stdin: impl BufRead, mut out: impl Write) -> R<()> {
    use wtn_zyme::LIMIT;
    let ioerr = |_| (11, 0);
    match args {
        [op] if op == "148" => wtn_zyme::book::effects::stage::serve(stdin, &mut out)?,
        [op] if op == "144" => wtn_zyme::book::fused::snapshot::stage::serve(stdin, &mut out)?,
        [op, args @ ..] if matches!(op.as_str(), "142" | "143") => {
            wtn_zyme::book::fused::snapshot::native(op, args, stdin, &mut out)?
        }
        [op, args @ ..] if op == "146" => {
            wtn_zyme::book::fused::history::join::native(args, stdin, &mut out)?
        }
        [op, tag, cap] => {
            let opcode = match op.as_str() {
                "122" => wtn_zyme::book::fused::history::pick::PREFIX,
                "104" => wtn_zyme::book::fused::MODE,
                "113" => wtn_zyme::book::fused::PHASE,
                "114" => wtn_zyme::book::fused::events::OP,
                "128" => wtn_zyme::book::fused::windows::OP,
                "131" => wtn_zyme::book::fused::windows::PROGRAM,
                "136" => wtn_zyme::book::fused::matrix::OP,
                _ => return Err((12, 0)),
            };
            let max = cap.parse::<usize>().map_err(|_| (27, 3))?;
            let mut expected = [0; 32];
            hex::decode_to_slice(tag, &mut expected).map_err(|_| (27, 2))?;
            let data = super::input(stdin)?;
            if data.len() > LIMIT {
                return Err((4, LIMIT));
            }
            let frame: Value = serde_json::from_slice(&data).map_err(|_| (13, 0))?;
            if opcode == wtn_zyme::book::fused::history::pick::PREFIX {
                out.write_all(&wtn_zyme::book::fused::history::pick::release(
                    &frame, &expected, max,
                )?)
                .map_err(ioerr)?;
            } else {
                if frame.get(1) != Some(&Value::from(opcode)) {
                    return Err((27, 1));
                }
                let compiled = Agent::open(None)?.prepare_commit(&frame)?;
                out.write_all(&compiled.release(&expected, max)?)
                    .map_err(ioerr)?;
            }
        }
        _ => return Err((27, 0)),
    }
    Ok(())
}
