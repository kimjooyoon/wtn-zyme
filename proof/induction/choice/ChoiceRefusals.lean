import LiveChoice
namespace ChoiceRefusals
open Zyme Selector
set_option maxRecDepth 8192
set_option maxHeartbeats 8000000
theorem wrongScope : ¬ (check {fixture with sinks := []} = some ()) := by decide +kernel
theorem fractional : ¬ (better ⟨100,97⟩ 300 = true) := by decide +kernel
theorem marginal : ¬ (robust [true,true,true,true,true,false,false,false,false] = true) := by decide +kernel
theorem tie : ¬ (peak [12,16] [11,12] = true) := by decide +kernel
theorem wrongPoll : ¬ (evidence check8 0 = true) := by decide +kernel
run_cmd Rewards.audit [``wrongScope,``fractional,``marginal,``tie,``wrongPoll]
end ChoiceRefusals
