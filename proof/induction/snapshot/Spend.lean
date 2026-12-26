import Quote
import Grouped

namespace Snapshot

open Zyme

def finish (has : UInt64) (sum gap ok free cut paid rest due : Value) : Result :=
  observe ⟨[],[(.num,due),(.num,paid),(.bit,ok),(.num,gap),(.num,some has)],
    [due,rest,paid,cut,free,ok,gap,sum]⟩

def computeQuote (cost stake earned has : UInt64) : Result :=
  let sum := applyOp .add (some cost) (some stake)
  let gap := applyOp .sat sum (some has)
  let ok := applyOp .ge (some has) (some cost)
  let free := applyOp .sub (some has) (some earned)
  let cut := applyOp .min free (some cost)
  let paid := applyOp .gate ok cut
  let rest := applyOp .sub (some cost) cut
  let due := applyOp .gate ok rest
  finish has sum gap ok free cut paid rest due

theorem concrete_quote (ρ : Inputs) (has : UInt64) :
    bytecode ρ has stack = computeQuote (ρ 0) (ρ 1) (ρ 2) has := rfl

theorem no_sum (has : UInt64) (gap ok free cut paid rest due : Value) :
    finish has none gap ok free cut paid rest due = none := by
  simp [finish,observe,keep]

theorem no_free (has : UInt64) (sum gap ok cut paid rest due : Value) :
    finish has sum gap ok none cut paid rest due = none := by
  simp [finish,observe,keep]

theorem complete (has sum gap ok free cut paid rest due : UInt64) :
    finish has (some sum) (some gap) (some ok) (some free) (some cut) (some paid)
      (some rest) (some due) =
    some [(.num,has),(.num,gap),(.bit,ok),(.num,paid),(.num,due)] := rfl

theorem bounded_min (a b : UInt64) :
    (min a b).toNat = min a.toNat b.toNat := by
  change (if a ≤ b then a else b).toNat = _
  simp only [Nat.min_def,UInt64.le_iff_toNat_le]
  split <;> rfl

theorem shortfall (s h : UInt64) :
    (if s < h then (0 : UInt64) else s - h).toNat = s.toNat - h.toNat := by
  split
  · rename_i lt
    rw [Nat.sub_eq_zero_of_le (Nat.le_of_lt (UInt64.lt_iff_toNat_lt.mp lt))]
    rfl
  · rename_i ge
    rw [UInt64.toNat_sub_of_le _ _ (UInt64.not_lt.mp ge)]

theorem full_quote (cost stake earned has : UInt64)
    (hs : cost.toNat + stake.toNat < UInt64.size) (he : earned ≤ has) :
    let gross := UInt64.ofNatLT (cost.toNat + stake.toNat) hs
    let gap := if gross < has then 0 else gross - has
    let ok := decide (has ≥ cost)
    let free := min (has - earned) cost
    computeQuote cost stake earned has =
      some [(.num,has),(.num,gap),(.bit,ok.toUInt64),(.num,if ok then free else 0),
        (.num,if ok then cost - free else 0)] := by
  have sub : ¬ has < earned := UInt64.not_lt.mpr he
  have safe : ¬cost < min (has - earned) cost := by
    rw [UInt64.lt_iff_toNat_lt,bounded_min]
    omega
  unfold computeQuote
  simp only [applyOp,Option.bind_eq_bind,Option.bind_some,compute,checked,dite_eq_left hs,
    ite_eq_right sub,ite_eq_right safe,complete]
  cases decide (has ≥ cost) <;> rfl

def words (r : Result) := r.map (fun vs => vs.map (fun x => x.2.toNat))
def includePrice (cost stake : UInt64) (r : Result) :=
  (words r).map (fun out => cost.toNat :: stake.toNat :: out)

theorem spend_exact (cost stake earned has : UInt64) :
    includePrice cost stake (computeQuote cost stake earned has) =
    Grouped.spend (cost.toNat,stake.toNat) earned.toNat has.toNat := by
  have bound : Grouped.limit = UInt64.size := rfl
  unfold Grouped.spend
  rw [bound]
  by_cases hs : cost.toNat + stake.toNat < UInt64.size
  · by_cases he : earned ≤ has
    · rw [full_quote cost stake earned has hs he]
      simp only [includePrice,words,Option.map_some,List.map_cons,List.map_nil,
        shortfall,UInt64.toNat_ofNatLT,hs,UInt64.le_iff_toNat_le.mp he,and_self,ite_true]
      by_cases enough : cost ≤ has
      · have safe : min (has-earned) cost ≤ cost := by
          rw [UInt64.le_iff_toNat_le,bounded_min]
          omega
        simp [ge_iff_le,enough,UInt64.le_iff_toNat_le.mp enough,UInt64.toNat_sub_of_le _ _ safe,
          bounded_min,UInt64.toNat_sub_of_le _ _ he]
        rfl
      · simp [ge_iff_le,enough,mt UInt64.le_iff_toNat_le.mpr enough]
        rfl
    · have bad : applyOp .sub (some has) (some earned) = none := by
        simp [applyOp,compute,UInt64.not_le.mp he]
      simp only [computeQuote,bad,no_free,mt UInt64.le_iff_toNat_le.mpr he,and_false,ite_false]
      rfl
  · have bad : applyOp .add (some cost) (some stake) = none := by simp [applyOp,compute,checked,hs]
    simp only [computeQuote,bad,no_sum,hs,false_and,ite_false]
    rfl

end Snapshot
