use super::{R, Value, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Capture {
    pub scope: &'static str,
    pub source: &'static str,
    pub runner: &'static str,
    pub script: &'static str,
    pub spec: &'static str,
    pub audit: &'static str,
    pub units: &'static [&'static str],
    pub requires: Option<&'static str>,
}

macro_rules! capture {
    ($scope:literal,$module:literal,$audit:literal,[$($unit:literal),+],$dep:expr)=>{
        Capture {
            scope:$scope,
            source:concat!("proof/induction/",$scope,"/",$module,".lean"),
            runner:concat!("proof/induction/",$scope,"/runner.rs"),
            script:concat!("proof/induction/",$scope,"/check.sh"),
            spec:concat!("proof/induction/",$scope,"/scope.json"),
            audit:concat!("proof/induction/",$scope,"/",$audit,".lean"),
            units:&[$($unit),+],
            requires:$dep
        }
    };
}

pub const CAPTURES: &[Capture] = &[
    capture!(
        "rewardflow",
        "LiveRewardFlow",
        "RewardFlowAudit",
        ["ReceiptReplay", "RewardFlow", "BoundReceipt"],
        None
    ),
    capture!(
        "rewardread",
        "LiveRead",
        "RewardReadAudit",
        ["Policy", "Routing", "Circuit"],
        None
    ),
    capture!(
        "rewardresume",
        "LiveResume",
        "RewardResumeAudit",
        ["Restore", "Resume", "ResumeWire", "ResumeFlow"],
        Some("rewardflow")
    ),
    capture!(
        "rewardrevision",
        "LiveRevision",
        "RewardRevisionAudit",
        ["Revision", "LiveBinding"],
        Some("rewardflow")
    ),
    capture!(
        "targetascii",
        "LiveAscii",
        "TargetAsciiAudit",
        ["Admission", "Emit", "Capture", "Bounds"],
        None
    ),
    capture!(
        "targethistory",
        "LiveHistory",
        "TargetHistoryAudit",
        ["Membership"],
        Some("rewardread")
    ),
    capture!(
        "choice",
        "LiveChoice",
        "ChoiceRefusals",
        [
            "Circuit",
            "Metric",
            "Masks",
            "Policy",
            "Support",
            "Counterexample"
        ],
        None
    ),
    capture!(
        "approval",
        "LiveApproval",
        "ApprovalRefusals",
        ["Opening", "Authorize", "Dispatch", "Link"],
        None
    ),
];

pub fn capture(key: &str) -> Option<Capture> {
    CAPTURES.iter().copied().find(|item| {
        [
            item.scope,
            item.runner,
            item.script,
            item.source,
            item.spec,
            item.audit,
        ]
        .contains(&key)
    })
}

pub(super) fn query(key: &str) -> R<Value> {
    let item = capture(key).ok_or((36, 0))?;
    let mut row = json!({"status":"index_only","scope":item.scope,"source":item.source,"requires":item.requires,
        "match":["sh",item.script,1],"emit":["sh","ci/blood/check.sh","capture",item.scope,"NEW_DIR"],
        "next":["edits"],"current":null,"authority":[]});
    if refusals(item.scope).is_some() {
        row["reject"] = json!(["reject", item.scope, 0]);
    }
    Ok(row)
}

pub fn refusals(scope: &str) -> Option<&'static str> {
    match scope {
        "choice" => Some(include_str!(
            "../../proof/induction/choice/ChoiceRefusals.lean"
        )),
        "approval" => Some(include_str!(
            "../../proof/induction/approval/ApprovalRefusals.lean"
        )),
        _ => None,
    }
}

pub fn excluded(source: &str) -> R<Vec<(&str, &str)>> {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("theorem "))
        .map(|line| {
            let (label, body) = line.split_once(" : ¬ (").ok_or((36, 0))?;
            let (claim, _) = body.rsplit_once(") := by ").ok_or((36, 0))?;
            Ok((label, claim))
        })
        .collect()
}
