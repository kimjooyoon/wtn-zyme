import Metric

namespace Selector

open Zyme

def pack (a b c d : Bool) :=
  weight a 1 + weight b 2 + weight c 4 + weight d 8

def guarded (a b c d : Pair) :=
  safe a && safe b && safe c && safe d

def admittedMask (a b c d : Pair) :=
  weight (guarded a b c d) (pack (better a 300) (better b 300) (better c 0) (better d 0))

def targetMask (a b c d : Pair) :=
  pack (meets a 1000) (meets b 1000) (meets c 100) (meets d 100)

def answer (a b c d : Pair) : Result :=
  some [(.num,.ofNat (admittedMask a b c d)),(.num,.ofNat (targetMask a b c d))]

theorem cap (b : Bool) (n : Nat) : weight b n ≤ n := by
  cases b <;> simp [weight]

theorem lowerTwo (a b : Bool) :
    applyOp .add (value (weight a 1)) (value (weight b 2)) =
    value (weight a 1 + weight b 2) := by
  have h := cap a 1
  have k := cap b 2
  have size : UInt64.size = 18446744073709551616 := rfl
  apply plus <;> omega

theorem lowerThree (a b c : Bool) :
    applyOp .add (value (weight a 1 + weight b 2)) (value (weight c 4)) =
    value (weight a 1 + weight b 2 + weight c 4) := by
  have h := cap a 1
  have k := cap b 2
  have l := cap c 4
  have size : UInt64.size = 18446744073709551616 := rfl
  apply plus <;> omega

theorem lowerFour (a b c d : Bool) :
    applyOp .add (value (weight a 1 + weight b 2 + weight c 4)) (value (weight d 8)) =
    value (pack a b c d) := by
  have h := cap a 1
  have k := cap b 2
  have l := cap c 4
  have m := cap d 8
  have size : UInt64.size = 18446744073709551616 := rfl
  unfold pack
  apply plus <;> omega

theorem combine (a b c d : Pair) :
    finish (reference a 300 1000 1) (reference b 300 1000 2)
      (reference c 0 100 4) (reference d 0 100 8) = answer a b c d := by
  simp only [finish,reference,both,lowerTwo,lowerThree,lowerFour,gated]
  rfl

def pair (ρ : Inputs) (i j : UInt8) : Pair := ⟨(ρ i).toNat,(ρ j).toNat⟩

def Legal (ρ : Inputs) := Input (pair ρ 0 1) ∧ Input (pair ρ 2 3) ∧
  Input (pair ρ 4 5) ∧ Input (pair ρ 6 7)

def specification (ρ : Inputs) : Result :=
  answer (pair ρ 0 1) (pair ρ 2 3) (pair ρ 4 5) (pair ρ 6 7)

theorem measured (ρ : Inputs) (i j : UInt8) (t g w : Nat) :
    metric (pair ρ i j) t g w = cell (ρ i) (ρ j) (.ofNat t) (.ofNat g) (.ofNat w) := by
  simp [pair,metric]

theorem arithmetic {ρ : Inputs} (ok : Legal ρ) : computeMasks ρ = specification ρ := by
  obtain ⟨a,b,c,d⟩ := ok
  have t : 300 ≤ 300 := Nat.le_refl _
  have u : 0 ≤ 300 := Nat.zero_le _
  have g : 1000 ≤ 1000 := Nat.le_refl _
  have h : 100 ≤ 1000 := by decide
  rw [specification,← combine,← calibrated a t g,← calibrated b t g,
    ← calibrated c u h,← calibrated d u h,measured,measured,measured,measured]
  rfl

theorem correct {p : Packet} (valid : check p = some ()) (source : parseJob p.job = some graph)
    {ρ : Inputs} (ok : Legal ρ) :
    invoke p ρ = specification ρ ∧ meaning p ρ = specification ρ := by
  rw [← arithmetic ok]
  exact checkedJob valid source ρ

theorem total {p : Packet} (valid : check p = some ()) (source : parseJob p.job = some graph)
    {ρ : Inputs} (ok : Legal ρ) : (invoke p ρ).isSome = true := by
  rw [(correct valid source ok).1]
  rfl

end Selector

run_cmd Rewards.audit [``Selector.cap,``Selector.lowerTwo,``Selector.lowerThree,
  ``Selector.lowerFour,``Selector.combine,``Selector.measured,``Selector.arithmetic,
  ``Selector.correct,``Selector.total]
