import LiveBinding

namespace RewardRevision

run_cmd Rewards.audit [
  ``local_check,``unchanged,``stale,``stale_index,
  ``duplicate,``accepted,``bound_commit,``paid,
  ``after_commit,``unbound,``verify]

end RewardRevision
