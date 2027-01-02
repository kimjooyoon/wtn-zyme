import LiveApproval
namespace ApprovalRefusals
open Zyme Selector Approval Octets
set_option maxRecDepth 8192
set_option maxHeartbeats 8000000
theorem wrongStep : ¬ (promote newPin 15 1 original = wire0) := by decide +kernel
theorem swapped : ¬ (wire0 = wire1) := by decide +kernel
theorem dropped : ¬ (restore oldPin wire1.dropLast = original) := by decide +kernel
theorem wrongOrders : ¬ (Shape oldPin ledger 18 original) := by decide +kernel
theorem wrongBuyer : ¬ (candidates records {consent0 with buyer := 3} = [record0]) := by decide +kernel
theorem firstMatch : ¬ (candidates (record0 :: records) consent0 = [record0]) := by decide +kernel
theorem pollElapsed : ¬ (Selector.enabled 0 record1.chosen = true) := by decide +kernel
theorem rollback : ¬ ((run (policy id) failing 0 (.ok (some bound0))).state = 0) := by decide +kernel
theorem globalOnce : ¬ (let submit := fun n => (run (policy id) failing n (.ok (some bound0))).state; submit (submit 0) = 1) := by decide +kernel
run_cmd Rewards.audit [``wrongStep,``swapped,``dropped,``wrongOrders,``wrongBuyer,``firstMatch,``pollElapsed,``rollback,``globalOnce]
end ApprovalRefusals
