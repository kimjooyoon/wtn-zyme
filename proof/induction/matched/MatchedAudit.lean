import MatchedReceipt
import LaneProof

namespace MatchedBridge

run_cmd Lanes.audit [
  ``within_empty,``within_cons,``scan_none,``scan_first,
  ``cut_iff,``first_unique,``position_none,``position_first,
  ``no_refusal,``decision,``rejected,``scope_index,
  ``stale_version,``capacity,``state_index,``readback,
  ``committed,``rollback,``precedence]

end MatchedBridge
