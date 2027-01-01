#[path = "../../source/src/advance/award/checkpoint.rs"]
mod checkpoint;
#[path = "../../source/src/advance/award/discovery.rs"]
mod discovery;
#[path = "../../perf/src/meter.rs"]
mod meter;
#[path = "../../source/src/advance/award/series.rs"]
mod series;
use serde_json::{Value, json};
use series::*;
use std::{hint::black_box, time::Instant};
use wtn_zyme::{Kernel, Projector, compile};

fn execute(
    arm: usize,
    input: &[Row],
    out: &mut [u64],
    k: &mut Kernel<'_>,
    project: &mut Projector<'_>,
) {
    match arm {
        0 => {
            for (x, y) in input.iter().zip(out) {
                *y = original(*x);
            }
        }
        1 => {
            for (x, y) in input.iter().zip(out) {
                *y = k.apply(x).unwrap()[0];
            }
        }
        2 => k.batch(input.as_flattened(), out).unwrap(),
        3 => project.batch(input.as_flattened(), out).unwrap(),
        _ => unreachable!(),
    }
}

fn measure(kind: usize, program: &[u8]) -> Value {
    let rows: Vec<_> = (0..ROWS).map(|i| row(kind, i as u64)).collect();
    let expected: Vec<_> = rows.iter().copied().map(original).collect();
    let mut out = vec![0; ROWS];
    let mut elapsed = [[0; PAIRS]; 4];
    let mut peak = [0; 4];
    let mut setup = [[0; 3]; 2];
    let mut first = [0; 4];
    let base = meter::reset();
    let at = Instant::now();
    let plan = compile(program).unwrap();
    let mut scalar = plan.kernel().unwrap();
    let mut vector = plan.kernel().unwrap();
    let compile_ns = at.elapsed().as_nanos() as u64;
    let compile_peak = meter::peak(base);
    let compile_held = meter::reset() - base;
    let base = meter::reset();
    let at = Instant::now();
    let mut projector = black_box(&plan).projector().unwrap();
    let prove_ns = at.elapsed().as_nanos() as u64;
    let prove_peak = meter::peak(base);
    assert!(projector.fused());
    assert_eq!((prove_peak, meter::reset()), (0, base));
    for i in 0..=PAIRS {
        for offset in 0..4 {
            let arm = (i + offset) % 4;
            let kernel = if arm == 1 { &mut scalar } else { &mut vector };
            out.fill(u64::MAX - 2);
            let initial = meter::reset();
            let start = Instant::now();
            execute(
                arm,
                black_box(&rows),
                black_box(&mut out),
                kernel,
                &mut projector,
            );
            black_box(&out);
            let ns = start.elapsed().as_nanos() as u64;
            let bytes = meter::peak(initial);
            let held = meter::reset();
            assert_eq!(out, expected);
            if i == 0 {
                first[arm] = ns;
                if matches!(arm, 0 | 3) {
                    assert_eq!((bytes, held), (0, initial));
                } else {
                    setup[arm - 1] = [ns, bytes as u64, (held - initial) as u64];
                }
            } else {
                assert_eq!(held, initial);
                elapsed[arm][i - 1] = ns;
                peak[arm] = peak[arm].max(bytes);
            }
        }
    }
    let [wtn, kernel, batch, fused] = elapsed;
    let stats = [wtn, kernel, batch].map(quantiles);
    let optimized = quantiles(fused);
    let decision = compare(stats, optimized);
    let speed = speed_target(stats);
    json!({
        "case":NAMES[kind],
        "rows":rows.len(),"input_sha256":digest(&serde_json::to_vec(&rows).unwrap()),
        "output_sha256":digest(&serde_json::to_vec(&expected).unwrap()),
        "nonzero":expected.iter().filter(|&&v| v!=0).count(),
        "compile_both_ns_peak_held":[compile_ns,compile_peak,compile_held],
        "first_ns":first[..3],"warmup_zyme_ns_peak_held":setup,
        "ns":stats,"peak_increment_B":peak[..3],"samples_ns":[wtn,kernel,batch],
        "projector":{"prove_ns":prove_ns,"prove_peak_B":prove_peak,"first_ns":first[3],
        "samples_ns":fused,"ns":optimized,"peak_increment_B":peak[3],"decision":decision},
        "p95_1000x":speed,"memory_1000x":null
    })
}

fn prepare<T>(create: impl FnOnce() -> T) -> (T, [u64; 3]) {
    let base = meter::reset();
    let start = Instant::now();
    let data = black_box(create());
    let ns = start.elapsed().as_nanos() as u64;
    let peak = meter::peak(base) as u64;
    let held = (meter::reset() - base) as u64;
    (data, [ns, peak, held])
}

fn discovery_cost(n: usize) -> Value {
    let case = discovery::Case::new(n).unwrap();
    let rows = case.history.as_slice();
    let (wtn, baseline) =
        prepare(|| discovery::original::Original::prepare(black_box(rows)).unwrap());
    let (mut kernel, interpreted) =
        prepare(|| wtn_zyme::Discovery::interpreted(black_box(rows)).unwrap());
    let (zyme, compiled) = prepare(|| wtn_zyme::Discovery::prepare(black_box(rows)).unwrap());
    let mut output = vec![[0; 4]; ROWS];
    let mut samples = [[0; PAIRS]; 3];
    let mut peak = [0; 3];
    let mut first = [0; 3];
    for round in 0..=PAIRS {
        for arm in [round % 3, (round + 1) % 3, (round + 2) % 3] {
            output.fill([u64::MAX; 4]);
            let base = meter::reset();
            let at = Instant::now();
            let iter = black_box(&case.rows).iter().zip(black_box(&mut output));
            if arm == 0 {
                for (&x, y) in iter {
                    *y = wtn.check(x);
                }
            } else if arm == 1 {
                for (&x, y) in iter {
                    *y = kernel(x).unwrap();
                }
            } else {
                for (&x, y) in iter {
                    *y = zyme.check(x).unwrap();
                }
            }
            black_box(&output);
            let ns = at.elapsed().as_nanos() as u64;
            peak[arm] = peak[arm].max(meter::peak(base) as u64);
            assert_eq!(meter::reset(), base);
            assert_eq!(output, case.expected);
            if round == 0 {
                first[arm] = ns;
            } else {
                samples[arm][round - 1] = ns;
            }
        }
    }
    case.check().unwrap();
    case.record([baseline, interpreted, compiled], first, peak, samples)
}

fn order_cost() -> Value {
    let trial = discovery::order::Trial::new().unwrap();
    let mut output = vec![([0; 64], [0; 3]); trial.inputs.len()];
    let mut samples = [[0; PAIRS]; 3];
    let mut first = [0; 3];
    let mut peaks = [0; 3];
    for round in 0..=PAIRS {
        for offset in 0..3 {
            let arm = (round + offset) % 3;
            output.fill(([u8::MAX; 64], [u64::MAX; 3]));
            let base = meter::reset();
            let time = Instant::now();
            for (b, out) in black_box(&trial.inputs).iter().zip(black_box(&mut output)) {
                *out = b.execute(arm).unwrap();
            }
            black_box(&output);
            let ns = time.elapsed().as_nanos() as u64;
            peaks[arm] = peaks[arm].max(meter::peak(base) as u64);
            assert_eq!(meter::reset(), base);
            assert_eq!(output, trial.expected);
            if round == 0 {
                first[arm] = ns;
            } else {
                samples[arm][round - 1] = ns;
            }
        }
    }
    trial.check().unwrap();
    trial.record(first, peaks, samples)
}

fn measure_checkpoint<const N: usize>(t: checkpoint::Trial<N>) -> Value
where
    [u64; N]: checkpoint::Rule,
{
    use checkpoint::WIDTH;
    let mut out = vec![0; ROWS];
    let mut series = [[0; PAIRS]; WIDTH];
    let mut first = [0; WIDTH];
    let mut peaks = [0; WIDTH];
    for i in 0..=PAIRS {
        for k in 0..WIDTH {
            let arm = (i + k) % WIDTH;
            out.fill(u64::MAX);
            let base = meter::reset();
            let start = Instant::now();
            black_box(&t).execute(arm, black_box(&mut out)).unwrap();
            black_box(&out);
            let elapsed = start.elapsed().as_nanos() as u64;
            peaks[arm] = peaks[arm].max(meter::peak(base) as u64);
            assert_eq!(meter::reset(), base);
            assert_eq!(out, t.expected);
            if i == 0 {
                first[arm] = elapsed;
            } else {
                series[arm][i - 1] = elapsed;
            }
        }
    }
    t.record(first, peaks, series).unwrap()
}

fn main() {
    if cfg!(debug_assertions) {
        panic!("release_required");
    }

    let (origin, supplied) = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => (Value::Null, None),
        [sha, run, attempt, proof] => (
            json!([
                sha,
                run.parse::<u64>().unwrap(),
                attempt.parse::<u64>().unwrap()
            ]),
            Some(serde_json::from_str::<Value>(proof).unwrap()),
        ),
        _ => panic!("review_args"),
    };
    let spec = spec();
    let ir: Vec<u8> = serde_json::from_value(spec["ir"].clone()).unwrap();
    let cases = [0, 1, 2, 3].map(|case| measure(case, &ir));
    let (image, bytes) = image_digest();
    assert!(origin.is_null() || bytes <= IMAGE_LIMIT);
    let build = supplied.unwrap_or_else(|| json!([image, null, null]));
    assert_eq!(build[0], image);
    assert!(discovery::original::pinned());
    let admission = discovery::report(json!(discovery::HISTORY.map(discovery_cost)), order_cost());
    let order = &admission["order"];
    assert!(
        order["counts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n.as_u64().unwrap() > 0)
    );
    let guards = checkpoint::report(json!([
        measure_checkpoint(checkpoint::counters()),
        measure_checkpoint(checkpoint::timing()),
        measure_checkpoint(checkpoint::locked())
    ]))
    .unwrap();
    let result = report(
        origin,
        json!(cases),
        &spec,
        &build,
        bytes,
        admission,
        guards,
    )
    .to_string();
    assert!(result.len() < REPORT_LIMIT);
    println!("{result}");
}

fn image_digest() -> (String, u64) {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    #[cfg(target_os = "linux")]
    let path = "/proc/self/exe";
    #[cfg(not(target_os = "linux"))]
    let path = std::env::current_exe().unwrap();
    let file = std::fs::File::open(path).unwrap();
    let len = file.metadata().unwrap().len();
    assert!((1..=32 << 20).contains(&len));
    let mut h = Sha256::new();
    let mut reader = file.take(len + 1);
    let mut block = [0; 16384];
    loop {
        let n = reader.read(&mut block).unwrap();
        if n == 0 {
            break;
        }
        h.update(&block[..n]);
    }
    assert_eq!(reader.limit(), 1);
    (hex::encode(h.finalize()), len)
}
