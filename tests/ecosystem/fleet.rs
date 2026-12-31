use super::{Digest, Sha256, Value, fs, open, words};
use std::process::Command;

const SOURCE: &str = "7d9e563f1e2f19e37280673e3b795fa5ccdaeca5d4371e621d579936c0bb7084";
const TRANSCRIPT: &str = "177afd82af9316f599ea66f51a0fb3fb17fe4874f052d6a3e023d11573a7d1f7";

fn snapshots() -> Vec<[u64; 8]> {
    let cases: Value = serde_json::from_str(include_str!("../../ecosystem/cases.json")).unwrap();
    let each = |key: &str| cases["fleet"][key].as_array().unwrap();
    let mut rows = vec![];
    for now in [86400u64, 1_800_000_000] {
        for phase in each("phases") {
            for expiry in [now, now + 86400] {
                for posture in [now, now + 86400] {
                    for job in each("jobs") {
                        for age in each("reports").iter().chain([&Value::from(-899)]) {
                            let last = age.as_i64().map(|d| now.checked_add_signed(d).unwrap());
                            rows.push([
                                u64::from(phase == "active"),
                                expiry,
                                posture,
                                job[0].as_u64().unwrap(),
                                u64::from(job[1].as_bool().unwrap()),
                                u64::from(last.is_some()),
                                last.unwrap_or_default(),
                                now,
                            ]);
                        }
                    }
                }
            }
        }
    }
    rows
}

fn reference(source: &str, rows: &[[u64; 8]], statuses: &[Value]) -> Vec<u8> {
    assert_eq!(hex::encode(Sha256::digest(source.as_bytes())), SOURCE);
    let method = source
        .split_once("    fn status(")
        .unwrap()
        .1
        .split_once("\n}")
        .unwrap()
        .0;
    let program = format!(
        r#"
struct Snapshot {{
    phase: &'static str,
    expires: u64,
    posture_until: u64,
    queued: usize,
    pending: bool,
    last_report: Option<u64>,
}}
impl Snapshot {{
    fn status({method}
}}
fn main() {{
    for [active,expires,posture_until,queued,pending,has,last,t] in {rows:?} {{
        let s = Snapshot {{ phase: if active==1 {{"active"}} else {{"inactive"}}, expires,posture_until,queued:queued as usize,
            pending:pending==1,last_report:(has==1).then_some(last) }};
        println!("{{}}",s.status(t));
    }}
}}
"#
    );
    let path = std::env::temp_dir().join(format!("zyme-status-{}", std::process::id()));
    fs::DirBuilder::new().create(&path).unwrap();
    let dir = super::Dir(path);
    let src = dir.0.join("wtn_fleet.rs");
    let bin = dir.0.join("wtn_fleet");
    fs::write(&src, program).unwrap();
    assert!(
        Command::new("rustc")
            .arg(&src)
            .arg("-o")
            .arg(&bin)
            .status()
            .unwrap()
            .success()
    );
    let result = Command::new(bin).env_clear().output().unwrap();
    assert!(result.status.success());
    let codes = String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|name| statuses.iter().position(|v| v == name).unwrap() as u64)
        .collect::<Vec<_>>();
    assert_eq!(codes.len(), rows.len());
    words(&codes)
}

#[test]
fn archived_statuses_without_enrollment_or_signing() {
    let rows = snapshots();
    assert_eq!(rows.len(), 600);
    let input = rows.iter().flat_map(|r| words(r)).collect::<Vec<_>>();
    let protocol: Value =
        serde_json::from_str(include_str!("../../ecosystem/protocol.json")).unwrap();
    let statuses = protocol["domains"]["5"]["status"].as_array().unwrap();
    let packed = open().packed(5, &input).unwrap();
    assert_eq!(packed.len(), rows.len() * 8);
    assert_eq!(statuses.len(), 7);
    for n in 0..statuses.len() {
        assert!(
            packed
                .as_chunks::<8>()
                .0
                .contains(&(n as u64).to_le_bytes())
        );
    }
    if let Some(path) = std::env::var_os("ZYME_FLEET_SOURCE") {
        let actual = reference(&fs::read_to_string(path).unwrap(), &rows, statuses);
        assert_eq!(packed.iter().zip(&actual).position(|(a, b)| a != b), None);
    }
    let mut commitment = Sha256::new();
    commitment.update(SOURCE);
    commitment.update(serde_json::to_vec(statuses).unwrap());
    commitment.update(input);
    commitment.update(packed);
    assert_eq!(hex::encode(commitment.finalize()), TRANSCRIPT);
}
