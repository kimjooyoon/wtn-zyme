import Circuit

namespace RewardRead

run_cmd Rewards.audit [
  ``fee_exact,``fee_le,``conserved,``visible,
  ``private_row,``retract,``authorized_row,``threshold,
  ``increment,``subtract,``positive,``yes,
  ``no,``both,``unit_gate,``flags_exact,
  ``checks,``forget,``gate_ok,``route_exact,
  ``exact_circuit,``compiled,``disclose,``redact]

end RewardRead
