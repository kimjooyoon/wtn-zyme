import Counterexamples

namespace RewardSession

run_cmd Rewards.audit [
  ``trusted_only,``exact_match,``append,``no_fault,
  ``observed,``locked,``fail_closed,``all_slots,
  ``same_failure,``at_release,``accepted_iff,``disclosed_iff,
  ``reconnect,``replay_append,``denied_tail,``poisoned,
  ``compiled_replay,``missed_between_checks,``cannot_infer_stability,``verify,
  ``exact_rows,``altered,``rejects,``all_bad]

end RewardSession
