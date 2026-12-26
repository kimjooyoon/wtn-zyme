import Threshold

namespace Repack.Codec

abbrev Receipt := Nat × Option Nat

def projectReceipt (unadvanced : Bool) : Nat → Receipt
  | 0 => (0,none)
  | 1 => (1,if unadvanced then none else some 1)
  | n + 2 => (1,some (n+2))

def recover (fromApplication : Bool) (r : Receipt) : Option Nat :=
  if fromApplication then
    match r with
    | (0,none) => some 0
    | (1,none) => some 1
    | (1,some (k+1)) => some (k+1)
    | _ => none
  else none

def report (unadvanced : Bool) (result : Option (Nat × List Nat)) : Option Receipt :=
  result.map fun v => projectReceipt unadvanced v.1

theorem roundTrip (unadvanced : Bool) (k : Nat) :
    recover true (projectReceipt unadvanced k) = some k := by
  match k with
  | 0 => rfl
  | 1 => cases unadvanced <;> rfl
  | _+2 => rfl

theorem guarded (fromApplication : Bool) (r : Receipt) (k : Nat) :
    recover fromApplication r = some k ↔
      fromApplication = true ∧ ∃ stopped, projectReceipt stopped k = r := by
  constructor
  · cases fromApplication with
    | false => simp [recover]
    | true =>
      intro ok
      refine ⟨rfl,?_⟩
      simp only [recover,ite_true] at ok
      split at ok
      · cases ok
        exact ⟨true,rfl⟩
      · cases ok
        exact ⟨true,rfl⟩
      · cases ok
        rename_i n
        cases n <;> exact ⟨false,rfl⟩
      · contradiction
  · rintro ⟨rfl,stopped,rfl⟩
    exact roundTrip stopped k

theorem resolved (r : Option (Nat × List Nat)) (stopped : Bool) :
    (report stopped r).bind (recover true) = r.map Prod.fst := by
  cases r <;> simp [report,roundTrip]

theorem statusRequired :
    ¬ ∃ f : Option Nat → Nat, ∀ k, f (projectReceipt true k).2 = k := by
  rintro ⟨f,h⟩
  exact Nat.zero_ne_one ((h 0).symm.trans (h 1))

theorem unchecked (s : Option Receipt) : s.bind (recover false) = none := by
  cases s <;> rfl

theorem edgeCases :
    parse accounts (lead accounts .pay ++ [48,49,10]) = none ∧
    parse accounts (lead accounts .pay ++ [49,51,32,10]) = none ∧
    parse accounts (lead accounts .pay ++ [49,51]) = none ∧
    parse accounts (lead accounts .pay ++ decimal (2^64) ++ [10]) = none ∧
    parse accounts (lead accounts .pay ++ [49,56,52,52,54,55,52,52,48,55,51,55,48,57,53,53,49,54,49,53,10]) =
      some ⟨.pay,18446744073709551615⟩ := by decide +kernel

end Repack.Codec

run_cmd Rewards.audit [``Repack.Codec.roundTrip,``Repack.Codec.guarded,
  ``Repack.Codec.resolved,``Repack.Codec.statusRequired,``Repack.Codec.unchecked,``Repack.Codec.edgeCases]
