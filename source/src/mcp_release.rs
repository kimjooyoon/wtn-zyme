use crate::{Graph, Result, Value, advance::repeat::execute::Bound, hash, json};
use aws_lc_rs::signature::{ML_DSA_87, UnparsedPublicKey};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::OpenOptions,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(test)]
mod tests;

const DOMAIN: &str = "wtn.zyme.graph.mcp.1";
const MANAGED: &str = "wtn.zyme.agent.mcp.1";
const KEY: usize = 2592;
const SIG: usize = 4627;
const SIZE: usize = 16 + KEY + SIG;
const HOUR: u64 = 3600;
const ISSUER: &str = "ZYME_MCP_ISSUER_SHA256";
const LATEST: &str = "ZYME_MCP_LATEST_SHA256";
const FILE: &str = "ZYME_MCP_PROOF";
const DRAFT: &str = "ZYME_MCP_REQUEST";

fn ensure(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err("pq_mcp_release".into())
    }
}

fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "pq_mcp_clock")?
        .as_secs())
}

fn open(path: &Path, max: usize) -> Result<std::fs::File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    ensure(m.is_file() && m.len() > 0 && m.len() <= max as u64)?;
    Ok(f)
}

fn image() -> Result<String> {
    let max = 256 << 20;
    let file = open(&env::current_exe()?, max)?;
    let size = file.metadata()?.len();
    let mut h = Sha256::new();
    let mut buf = [0; 16384];
    let mut input = file.take(size + 1);
    let mut total = 0;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    ensure(total == size)?;
    Ok(hex::encode(h.finalize()))
}

fn binding(g: &Graph, bound: Option<&Bound<'_>>, image: &str) -> Result<Value> {
    ensure(crate::record::digest(&json!(image)) && crate::record::digest(&json!(g.epoch)))?;
    let table = hash(&serde_json::to_vec(&g.report())?);
    let extra = hash(&serde_json::to_vec(&(
        &g.report,
        &g.ledger,
        &g.trials,
        &g.comparison,
    ))?);
    Ok(json!([
        env::consts::OS,
        env::consts::ARCH,
        image,
        g.epoch,
        table,
        extra,
        g.replica.as_ref().map(|i| &i.epoch),
        bound.map(Bound::pin)
    ]))
}

fn message(target: &Value, issuer: &str, start: u64, end: u64) -> Result<Vec<u8>> {
    ensure(
        crate::record::digest(&json!(issuer))
            && issuer.bytes().any(|x| x != b'0')
            && start != 0
            && end > start
            && end - start <= HOUR,
    )?;
    Ok(serde_json::to_vec(&(
        if target.is_object() { MANAGED } else { DOMAIN },
        "ML-DSA-87",
        "kimjooyoon/wtn-zyme",
        issuer,
        start,
        end,
        target,
    ))?)
}

pub(crate) struct Lease {
    opened: u64,
    end: u64,
    clock: Instant,
}

impl Lease {
    fn valid(&self, wall: u64, elapsed: u64) -> bool {
        wall >= self.opened && wall < self.end && elapsed < self.end - self.opened
    }

    pub(crate) fn fresh(&self) -> bool {
        now().is_ok_and(|wall| self.valid(wall, self.clock.elapsed().as_secs()))
    }
}

fn check(
    target: &Value,
    issuer: &str,
    latest: &str,
    raw: &[u8],
    at: u64,
    clock: Instant,
) -> Result<Lease> {
    ensure(raw.len() == SIZE && crate::record::digest(&json!(latest)))?;
    let start = u64::from_be_bytes(raw[..8].try_into()?);
    let end = u64::from_be_bytes(raw[8..16].try_into()?);
    let key = &raw[16..16 + KEY];
    let data = message(target, issuer, start, end)?;
    ensure(start <= at && at < end && hash(key) == issuer && hash(&data) == latest)?;
    UnparsedPublicKey::new(&ML_DSA_87, key)
        .verify(&data, &raw[16 + KEY..])
        .map_err(|_| "pq_mcp_signature")?;
    Ok(Lease {
        opened: at,
        end,
        clock,
    })
}

pub(crate) fn authorize(g: &Graph, bound: Option<&Bound<'_>>) -> Result<Option<Lease>> {
    approve(|| binding(g, bound, &image()?))
}

fn approve(target: impl FnOnce() -> Result<Value>) -> Result<Option<Lease>> {
    let issuer = env::var(ISSUER).map_err(|_| "pq_mcp_issuer_required")?;
    let target = target()?;
    if let Some(window) = env::var_os(DRAFT) {
        ensure(env::var_os(FILE).is_none() && env::var_os(LATEST).is_none())?;
        let [start, end]: [u64; 2] = serde_json::from_str(window.to_str().ok_or("pq_mcp_window")?)?;
        let msg = message(&target, &issuer, start, end)?;
        println!(
            "{}",
            json!({"message_hex":hex::encode(&msg),"sha256":hash(&msg),
            "authority":[],"sign":false,"serve":false,"install":false,"retry":false})
        );
        return Ok(None);
    }
    let latest = env::var(LATEST).map_err(|_| "pq_mcp_latest_required")?;
    let path = env::var_os(FILE).ok_or("pq_mcp_proof_required")?;
    let mut bytes = [0u8; SIZE];
    let mut f = open(Path::new(&path), SIZE)?;
    f.read_exact(&mut bytes)?;
    ensure(f.read(&mut [0])? == 0)?;
    let lease = check(&target, &issuer, &latest, &bytes, now()?, Instant::now())?;
    ensure(lease.fresh())?;
    Ok(Some(lease))
}

pub(crate) fn managed(profile: Option<(&str, &str)>) -> Result<bool> {
    let mut agent = wtn_zyme::Agent::managed().map_err(|_| "pq_mcp_context")?;
    let Some(lease) = approve(|| {
        let context = crate::session::prepare(&mut agent, profile).map_err(|_| "pq_mcp_context")?;
        Ok(json!({"os":env::consts::OS,"arch":env::consts::ARCH,
            "exe":image()?,"context":hash(&serde_json::to_vec(&context)?)}))
    })?
    else {
        return Ok(true);
    };
    serve(lease, crate::session::definition(), |args| agent.tool(args))
}

pub(crate) fn serve(
    lease: Lease,
    definition: Value,
    mut dispatch: impl FnMut(&Value) -> Value,
) -> Result<bool> {
    let mut active = true;
    crate::rpc::serve(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        definition,
        |args| {
            active &= lease.fresh();
            if active {
                let answer = dispatch(args);
                active &= lease.fresh();
                if active {
                    return answer;
                }
            }
            json!({"fault":"pq_mcp_expired","authority":[],"retry":false})
        },
    )
    .map_err(|_| "transport")?;
    Ok(true)
}

pub(crate) fn policy() -> Value {
    json!({"id":DOMAIN,"algorithm":"ML-DSA-87","host":[ISSUER,LATEST,FILE],
        "managed":{"id":MANAGED,"argv":[17],"profile":[17,741,"sha256","file"],
            "target":["arch","context","exe","os"],"context":["profile_sha256_or_null","impact_receipt_or_null"]},
        "graph":[17,"graph","sha256"],"inspect":[17,87],
        "external":["trusted_executable","issuer_key_sha256","latest_message_sha256","trusted_clock"],
        "request_only":[ISSUER,DRAFT,"[start_s,end_s]"],"max_window_s":HOUR,
        "message":["domain","algorithm","repository","issuer","start_s","end_s",
            ["os","arch","exe","epoch","graph","attachments","replica","bound"]],
        "proof":["start_be64","end_be64",KEY,SIG],"ttl":"session_min_wall_monotonic",
        "unsigned_mcp":false,"fallback":false,"authority":[],"sign":false,"dispatch":false})
}
