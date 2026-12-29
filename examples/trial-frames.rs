use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PROTOCOLS: [&str; 3] = ["2025-03-26", "2025-06-18", "2025-11-25"];
const WIDTHS: [usize; 13] = [
    256, 1024, 4094, 4095, 4096, 4097, 5572, 8191, 8192, 8193, 16384, 32768, 65536,
];
const SITES: [usize; 5] = [0, 1, 2, 3, 6];

struct Case {
    version: &'static str,
    string: bool,
    eol: &'static str,
    site: usize,
    width: usize,
}
impl Case {
    fn id(&self, i: usize) -> Value {
        if self.string {
            json!(format!("q/{i}"))
        } else {
            json!(i)
        }
    }
    fn reject(&self, i: usize) -> bool {
        self.site == i && self.width > 8192
    }
    fn input(&self) -> Vec<u8> {
        let r = if self.reject(3) { 1 } else { 2 };
        let next = json!({"op":"next","ref":r});
        let feedback = json!({"op":"feedback","ref":r,"verdict":"useful","capability":0});
        let call = |args: &Value| json!({"method":"tools/call","params":{"name":"zyme_trial","arguments":args}});
        let tally = call(&json!({"op":"tally"}));
        let mut messages = vec![
            json!({"method":"initialize","params":{"protocolVersion":self.version}}),
            json!({"method":"notifications/initialized"}),
            json!({"method":"tools/list"}),
            call(&json!({"op":"trial"})),
            call(&json!({"op":"choice"})),
            call(&next),
            call(&feedback),
            call(&next),
            tally.clone(),
        ];
        if !self.reject(6) {
            messages.extend([call(&feedback), tally]);
        }
        messages.push(json!({"method":"ping"}));
        let mut bytes = Vec::new();
        for (i, mut m) in messages.into_iter().enumerate() {
            m["jsonrpc"] = json!("2.0");
            if i != 1 {
                m["id"] = self.id(i.saturating_sub(1));
            }
            let start = bytes.len();
            if self.site == i {
                let path = if i == 0 { "capabilities" } else { "_meta" };
                let key = if i == 0 {
                    "experimental"
                } else {
                    "io.example.fixture/label"
                };
                let pad = |x: String| {
                    if i == 0 {
                        json!({"fixture":x})
                    } else {
                        json!(x)
                    }
                };
                m["params"][path][key] = pad("\u{1f310}".into());
                let n = self.width - self.eol.len() - m.to_string().len();
                m["params"][path][key] = pad(format!("\u{1f310}{}", "m".repeat(n)));
            }
            serde_json::to_writer(&mut bytes, &m).unwrap();
            bytes.extend_from_slice(self.eol.as_bytes());
            if self.site == i {
                assert_eq!(bytes.len() - start, self.width);
            }
        }
        bytes
    }
    fn verify(&self, bytes: &[u8]) -> usize {
        let lines: Vec<_> = std::str::from_utf8(bytes).unwrap().lines().collect();
        let rows: Vec<Value> = lines
            .iter()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(rows.len(), if self.reject(6) { 9 } else { 11 });
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row["id"], self.id(i));
            assert_eq!(row["jsonrpc"], "2.0");
        }
        assert_eq!(rows.last().unwrap()["result"], json!({}));
        let at = self.site.saturating_sub(1);
        if self.width > 8192 && self.site != 1 {
            assert_eq!(rows[at]["error"]["code"], -32600);
            assert_eq!(rows[at]["error"]["data"]["max_wire_bytes"], 8192);
        }
        if !self.reject(0) {
            assert_eq!(rows[0]["result"]["protocolVersion"], self.version);
        }
        if self.reject(0) || self.reject(1) {
            assert!(
                rows[1..rows.len() - 1]
                    .iter()
                    .all(|r| r["error"]["code"] == -32002)
            );
        } else {
            if !self.reject(2) {
                assert_eq!(rows[1]["result"]["tools"][0]["name"], "zyme_trial");
                assert_eq!(
                    rows[1]["result"]["tools"][0]["_meta"],
                    json!({"io.github.kimjooyoon/trialFrames":[1,8192,65536]})
                );
            }
            let value = |i: usize| {
                assert_eq!(rows[i]["result"]["isError"], false);
                serde_json::from_str::<Value>(
                    rows[i]["result"]["content"][0]["text"].as_str().unwrap(),
                )
                .unwrap()
            };
            if !self.reject(3) {
                assert_eq!(value(2)["data"][0][0], "scope");
            }
            let r = if self.reject(3) { 1 } else { 2 };
            assert_eq!(value(3)["ref"], r);
            assert_eq!(value(3)["data"][0][0], "verified");
            assert_eq!(value(4)["data"][0][0], "feedback");
            let tally = value(7);
            assert_eq!(tally["data"][0][0], "session");
            if self.reject(6) {
                assert_eq!(value(6)["data"], value(4)["data"]);
                assert_eq!(tally["data"][0][2], 0);
            } else {
                assert_eq!(value(5)["data"][0], json!([2, "choice", "useful", 0]));
                assert_eq!(value(6)["data"][0], json!(["done", r]));
                assert_eq!(tally["data"][0][2], 1);
                assert_eq!(value(8)["data"], value(5)["data"]);
                assert_eq!(value(9)["data"], tally["data"]);
            }
        }
        if self.site == 1 {
            0
        } else {
            lines[at].len() + 1
        }
    }
}

fn exchange(cmd: &mut Command, bytes: &[u8], cut: usize) -> std::process::Output {
    let mut p = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = p.stdin.take().unwrap();
    std::thread::scope(|scope| {
        let sender = scope.spawn(move || {
            input.write_all(&bytes[..cut])?;
            input.write_all(&bytes[cut..])
        });
        let result = p.wait_with_output();
        sender.join().unwrap().unwrap();
        result.unwrap()
    })
}

#[test]
fn drains_both_outputs_before_the_peer_consumes_the_tail() {
    use std::io::Read;
    const FLAG: &str = "ZYME_TRIAL_DUPLEX_TEST";
    let bytes = vec![b'x'; 1 << 20];
    if std::env::var_os(FLAG).is_some() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(10));
            std::process::exit(19);
        });
        std::io::stdout().write_all(&bytes).unwrap();
        std::io::stderr().write_all(&bytes).unwrap();
        let mut input = Vec::new();
        std::io::stdin().read_to_end(&mut input).unwrap();
        assert_eq!(input, bytes);
        return;
    }
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.env_clear().env(FLAG, "1").args([
        "--exact",
        "drains_both_outputs_before_the_peer_consumes_the_tail",
        "--nocapture",
    ]);
    let out = exchange(&mut cmd, &bytes, 1);
    assert!(out.status.success());
    assert_eq!(out.stderr, bytes);
    assert!(out.stdout.split(|&b| b != b'x').any(|p| p == bytes));
}

fn replay(bin: &str, bytes: &[u8], measure: bool) -> (Vec<u8>, u64) {
    let mut cmd = if measure {
        let mut time = Command::new("/usr/bin/time");
        if cfg!(target_os = "macos") {
            time.arg("-l");
        } else {
            time.args(["-f", "%M maximum resident"]);
        }
        time.arg(bin);
        time
    } else {
        Command::new(bin)
    };
    let cut = bytes.iter().position(|&b| b == 0xf0).unwrap() + 1;
    let output = exchange(cmd.env_clear(), bytes, cut);
    assert!(output.status.success());
    let rss = if measure {
        let log = std::str::from_utf8(&output.stderr).unwrap();
        let line = log
            .lines()
            .find(|s| s.contains("maximum resident"))
            .unwrap();
        line.split_whitespace()
            .next()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            * if cfg!(target_os = "macos") { 1 } else { 1024 }
    } else {
        0
    };
    (output.stdout, rss)
}

fn closed(bin: &str, data: &[u8], eof: bool) {
    let mut p = Command::new(bin)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = p.stdin.take().unwrap();
    std::thread::scope(|scope| {
        let sender = scope.spawn(move || {
            input.write_all(data).unwrap();
            (!eof).then_some(input)
        });
        let start = Instant::now();
        while p.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(5) {
                let _ = p.kill();
                let _ = p.wait();
                panic!("open");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        drop(sender.join().unwrap());
    });
    let output = p.wait_with_output().unwrap();
    assert!(output.status.success() && output.stdout.is_empty());
}

fn main() {
    let bin = std::env::args().nth(1).unwrap();
    let mut evidence = Vec::new();
    let mut seal = Sha256::new();
    for width in WIDTHS {
        let mut tally = [0usize; 4];
        let mut rss = 0;
        for version in PROTOCOLS {
            for string in [false, true] {
                for eol in ["\n", "\r\n"] {
                    for site in SITES {
                        let case = Case {
                            version,
                            string,
                            eol,
                            site,
                            width,
                        };
                        let input = case.input();
                        let measure =
                            version == PROTOCOLS[2] && !string && eol == "\n" && site == 6;
                        let (output, peak) = replay(&bin, &input, measure);
                        let response = case.verify(&output);
                        tally[if site == 1 {
                            2
                        } else {
                            usize::from(width > 8192)
                        }] += 1;
                        tally[3] += response;
                        rss = rss.max(peak);
                        seal.update(&input);
                        seal.update(&output);
                    }
                }
            }
        }
        assert!(rss > 0);
        evidence.push(json!([width, tally[0], tally[1], tally[2], tally[3], rss]));
    }
    let ping = r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#;
    closed(&bin, ping.as_bytes(), true);
    let mut bound = ping.as_bytes().to_vec();
    bound.resize(65536, b' ');
    closed(&bin, &bound, false);
    closed(&bin, format!("{ping:<8192}!\n").as_bytes(), false);
    closed(
        &bin,
        (format!(
            r#"{{"id":7,"id":5,"jsonrpc":"2.0","method":"ping","p":"{}"}}"#,
            "m".repeat(8192)
        ) + "\n")
            .as_bytes(),
        false,
    );
    println!(
        "{}",
        json!({"v":1,"protocols":PROTOCOLS,"lf_B":[8192,65536],"closed":4,"sessions":WIDTHS.len()*60,
        "fields":["request_B","accepted","refused","silent","response_sum_B","feedback_peak_B"],
        "rows":evidence,"sha256":hex::encode(seal.finalize())})
    );
}
