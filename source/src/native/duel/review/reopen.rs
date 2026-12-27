use super::{Path, Result, Value, answer, cases, check, framing, hash, json, launch, market};
use market::IMAGE;
use std::fs;

pub(in crate::native::duel) struct Reopened {
    pub image: Vec<u8>,
    pub prefix: usize,
    pub reads: [Vec<u8>; 2],
    pub source: Value,
}

fn command(bin: &Path, root: &Path, mode: u8, input: &[u8], expected: &[u8]) -> Result<Vec<u8>> {
    let r = launch::run(bin, mode, root, input, expected.len())?;
    check(
        r.status.success() && r.stderr.is_empty() && r.stdout == expected,
        "restart_reference",
    )?;
    Ok(r.stdout)
}

fn snapshot(n: usize) -> Result<Vec<u8>> {
    let mut free = 100u64;
    let mut held = Vec::new();
    for (claim, reward, by) in [
        ("left", 21, "maker"),
        ("middle", 40, "peer"),
        ("right", 21, "maker"),
    ]
    .into_iter()
    .take(n)
    {
        free -= reward;
        held.push(json!({"amount":null,"bond":null,"by":by,"claim":claim,"due_on_day":null,"payer":"buyer","phase":"offered","reward":reward,"stake":null}));
    }
    let mut v = serde_json::to_vec(
        &json!({"can_withdraw":null,"has":free,"held":held,"today":0,"who":"buyer"}),
    )?;
    v.push(10);
    Ok(v)
}

const REQUEST: &[u8] = b"balance buyer\n";
fn reopen(
    bin: &Path,
    data: &[u8],
    calls: &[(usize, &Value)],
    request: &[u8],
) -> Result<(Vec<u8>, String)> {
    let session = launch::fresh(data)?;
    let root = &session.0;
    let read = command(bin, root, 1, REQUEST, &snapshot(3)?)?;
    launch::image(root, IMAGE)?;
    let cmd = market::open(root, bin)?;
    let out = launch::capture(cmd, root, request, 1 << 18)?;
    check(out.status.success() && out.stderr.is_empty(), "restart_rpc")?;
    let actual = answer::outcomes(&out.stdout, calls)?;
    check(
        actual == [true, false, false, true, false, false],
        "restart_receipts",
    )?;
    launch::image(root, IMAGE)?;
    let bytes = fs::read(root.join("market.deals"))?;
    let digest = hash(&serde_json::to_vec(&(
        hash(&bytes),
        hash(&read),
        hash(&out.stdout),
        actual,
    ))?);
    Ok((bytes, digest))
}

pub(in crate::native::duel) fn collect(bin: &Path) -> Result<Reopened> {
    let root = launch::fresh(b"")?;
    let prefix = IMAGE.iter().position(|&b| b == 10).ok_or("restart_split")? + 1;
    let (head, tail) = IMAGE.split_at(prefix);
    let a = command(bin, &root.0, 0, head, b"{\"added\":1}\n")?;
    launch::image(&root.0, head)?;
    let before = command(bin, &root.0, 1, REQUEST, &snapshot(0)?)?;
    let bad = [tail, b"withdraw buyer 101\n"].concat();
    let refused = launch::run(bin, 0, &root.0, &bad, 4096)?;
    let error = crate::record::record(&refused.stdout)?;
    check(
        refused.status.code() == Some(1)
            && refused.stderr.is_empty()
            && error["error"] == "refused"
            && error["statement"] == 4,
        "restart_partial",
    )?;
    launch::image(&root.0, head)?;
    let b = command(bin, &root.0, 0, tail, b"{\"added\":3}\n")?;
    launch::image(&root.0, IMAGE)?;
    let image = fs::read(root.0.join("market.deals"))?;
    let rows = cases::cases(2, 883)?;
    let calls: Vec<_> = rows.iter().enumerate().map(|(i, v)| (i, &v[2])).collect();
    let request = framing::frames(&calls)?;
    let (first, one) = reopen(bin, &image, &calls, &request)?;
    let (second, two) = reopen(bin, &image, &calls, &request)?;
    check(
        one == two && first == image && second == image,
        "restart_reopen",
    )?;
    let source = json!({"groups":[1,3],"revision":[hash(head),hash(&image)],"ack":[hash(&a),hash(&b)],
        "before":hash(&before),"refused":[hash(&bad),hash(&refused.stdout)],"receipt_query":hash(&request),
        "reopen":[one,two],"receipts_per_open":calls.len(),"retry_payment":false});
    Ok(Reopened {
        image,
        prefix,
        reads: [first, second],
        source,
    })
}
