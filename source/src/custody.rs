use crate::{Result, Value, json};
use aws_lc_rs::signature::{ML_DSA_87, ParsedPublicKey};
use std::io::{self, BufRead};
use wtn_zyme::checkpoint::{
    CustodyMessage, custody_appointments, custody_bound, custody_contract, custody_extended,
    custody_messages, custody_opening, cutover_compare, cutover_contract, opening_contract,
};

#[cfg(test)]
mod tests;

fn authenticate<const N: usize>(messages: &[CustodyMessage; N]) -> Option<[usize; N]> {
    for group in messages {
        let keys = group
            .keys
            .iter()
            .map(|key| ParsedPublicKey::new(&ML_DSA_87, key))
            .collect::<std::result::Result<Vec<_>, _>>()
            .ok()?;
        for (idx, sig) in &group.signatures {
            keys.get(*idx)?.verify_sig(&group.message, sig).ok()?;
        }
    }
    Some(messages.each_ref().map(|g| g.signatures.len()))
}

fn report(counts: [usize; 7]) -> Value {
    json!({"basis":"seven_pinned_messages_only","suite":custody_contract()["suite"],
        "signature_counts":counts,"signatures_verified":true,"scope":"pinned_opening_only",
        "external_pins_authenticated":null,"report_authenticated":false,"archive_verified":false,
        "ledger_replayed":null,"current":null,"issuer_authorized":null,"independent_control":null,
        "ready":false,"authority":[],"write":false,"sign":false,"retry":false,"activation":false})
}

fn verify(pins: &[String], retained: &str, input: impl BufRead) -> Option<Value> {
    Some(report(authenticate(
        &custody_messages(pins, retained, input).ok()?,
    )?))
}

fn clock(s: &str) -> Option<u64> {
    let v = s.parse::<u64>().ok()?;
    (s == v.to_string()).then_some(v)
}

fn check(args: &[String], input: impl BufRead) -> Option<Value> {
    match args {
        [mode, pins @ ..] if mode == "3" && pins.len() == 6 => cutover_compare(pins, input).ok(),
        [mode, scope] if mode == "2" && scope == "0" => custody_opening(input).ok(),
        [mode, pins @ .., retained, now, elapsed]
            if matches!(mode.as_str(), "1" | "2") && pins.len() == 6 =>
        {
            let at = [clock(now)?, clock(elapsed)?];
            let bound = mode == "2";
            let (prior, live) = if bound {
                custody_bound(pins, retained, at, input)
            } else {
                custody_appointments(pins, retained, at, input)
            }
            .ok()?;
            let counts = authenticate(&prior)?;
            let mut out = report(authenticate(&live)?);
            out["basis"] = json!("pinned_ml_dsa_87_appointments_and_custody");
            if bound {
                out["basis"] = json!("pinned_opening_ml_dsa_87_appointments_and_custody");
                out["archive_bytes_matched"] = json!(true);
                out["opening_bytes_matched"] = json!(true);
                out["retiring_roster_matched"] = json!(true);
                out["balances_checked"] = json!(true);
                out["historical_height"] = json!(1);
                out["wtn"] = opening_contract()["wtn"].clone();
            }
            out["appointments"] = json!({"slots":[1,14],"signature_counts":counts});
            out["retiring_validators_verified"] = json!(false);
            out["window"] =
                json!({"caller_observation_s":at,"within":true,"clock_authenticated":false});
            Some(out)
        }
        [pins @ .., retained] => verify(pins, retained, input),
        _ => None,
    }
}

pub(crate) fn run(args: &[String]) -> Result<bool> {
    match args {
        [] => {
            println!("{}", custody_contract());
            return Ok(true);
        }
        [mode] if mode == "1" => {
            println!("{}", custody_extended());
            return Ok(true);
        }
        [mode] if mode == "3" => {
            println!("{}", cutover_contract());
            return Ok(true);
        }
        [mode] if mode == "2" => {
            println!("{}", opening_contract());
            return Ok(true);
        }
        _ => {}
    }
    if let Some(reply) = check(args, io::stdin().lock()) {
        println!("{reply}");
        return Ok(true);
    }
    println!(
        "{}",
        json!({"decision":"hold","signatures_verified":false,"current":null,
        "ready":false,"authority":[],"write":false,"sign":false,"retry":false,"activation":false})
    );
    Ok(false)
}
