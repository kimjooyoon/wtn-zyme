use crate::{Result, Value, json};
use aws_lc_rs::signature::{ML_DSA_87, ParsedPublicKey};
use std::io::{self, BufRead};
use wtn_zyme::checkpoint::{custody_contract, custody_messages};

#[cfg(test)]
mod tests;

fn verify(pins: &[String], retained: &str, input: impl BufRead) -> Option<Value> {
    let messages = custody_messages(pins, retained, input).ok()?;
    for group in &messages {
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
    let counts = messages.each_ref().map(|g| g.signatures.len());
    Some(
        json!({"basis":"seven_pinned_messages_only","suite":custody_contract()["suite"],
        "signature_counts":counts,"signatures_verified":true,"scope":"pinned_opening_only",
        "external_pins_authenticated":null,"report_authenticated":false,"archive_verified":false,
        "ledger_replayed":null,"current":null,"issuer_authorized":null,"independent_control":null,
        "ready":false,"authority":[],"write":false,"sign":false,"retry":false,"activation":false}),
    )
}

pub(crate) fn run(args: &[String]) -> Result<bool> {
    if args.is_empty() {
        println!("{}", custody_contract());
        return Ok(true);
    }
    if let [pins @ .., retained] = args
        && let Some(report) = verify(pins, retained, io::stdin().lock())
    {
        println!("{report}");
        return Ok(true);
    }
    println!(
        "{}",
        json!({"decision":"hold","signatures_verified":false,"current":null,
        "ready":false,"authority":[],"write":false,"sign":false,"retry":false,"activation":false})
    );
    Ok(false)
}
