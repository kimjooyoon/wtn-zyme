use super::{Relation, Relation::*};

#[rustfmt::skip]
pub(super) const EDGES: &[(&str,Relation,&str)] = &[
    ("task_graph",Offers,"claim_scope claim_commit claim_route"),
    ("wtn",Offers,"claim_scope claim_commit"),
    ("claim_scope",Uses,"write_program program_limits plan_reads"),
    ("claim_scope",CheckedBy,"src/book/program.rs tests/checks/claims.rs proof/ledger/Claims.lean"),
    ("claim_scope",Excludes,"implicit_write retry_uncertain_write"),
    ("claim_commit",Requires,"claim_scope host_authority verify_before_commit"),
    ("claim_commit",Uses,"claim_host"),
    ("claim_commit",CheckedBy,"src/book/program.rs tests/checks/claims.rs proof/ledger/Claims.lean"),
    ("claim_commit",Excludes,"implicit_write retry_uncertain_write"),
    ("claim_commit",MeasuredBy,"claim_pair"),
    ("claim_pair",Uses,"claim_route"),
    ("claim_pair",CheckedBy,"ci/claims.sh examples/evidence/claims.rs"),
    ("claim_host",Requires,"host_authority verify_before_commit exact_ledger"),
    ("claim_host",CheckedBy,"bridge/src/native/matched/claims.rs bridge/src/native/matched.rs bridge/claim/Cargo.toml examples/evidence/claims.rs"),
    ("claim_host",Excludes,"implicit_write retry_uncertain_write"),
    ("claim_route",Requires,"claim_host matched_output measured_cost"),
    ("claim_route",CheckedBy,"src/checks/supply/claims.rs tests/checks/claims.rs examples/evidence/claims.rs ci/claims.sh proof/ledger/Claims.lean"),
    ("claim_route",Excludes,"implicit_write retry_uncertain_write"),
];
