import Masks

namespace Selector

open Zyme

abbrev Id := Fin 4

def pick {α : Type} (i : Id) (a b c d : α) :=
  match i.val with
  | 0 => a
  | 1 => b
  | 2 => c
  | _ => d

theorem extract : ∀ (i : Id) (a b c d : Bool),
    (pack a b c d).testBit i.val = pick i a b c d := by decide +kernel

theorem bounded (a b c d : Bool) : pack a b c d < UInt64.size := by
  have size : UInt64.size = 18446744073709551616 := rfl
  have aa := cap a 1
  have bb := cap b 2
  have cc := cap c 4
  have dd := cap d 8
  unfold pack
  omega

def cost (p : Pair) (t : Nat) : Checks.Cost := ⟨p.base,p.trial,t⟩
def costs (a b c d : Pair) := [cost a 300,cost b 300,cost c 0,cost d 0]
def primary (i : Id) (a b c d : Pair) := pick i (cost a 300) (cost b 300) (cost c 0) (cost d 0)

theorem noRegression (a b c d : Pair) :
    guarded a b c d = true ↔ ∀ x ∈ costs a b c d, x.candidate ≤ x.original := by
  simp [guarded,safe,costs,cost,and_assoc]

theorem strict (i : Id) (a b c d : Pair) :
    pick i (better a 300) (better b 300) (better c 0) (better d 0) = true ↔
      let p := primary i a b c d
      p.original*p.tolerance+1 ≤ (p.original-p.candidate)*10000 := by
  simp only [primary,pick]
  split <;> simp only [better,cost,decide_eq_true_eq] <;> omega

theorem improved (i : Id) (a b c d : Pair) :
    (admittedMask a b c d).testBit i.val = true ↔
      Checks.admitted (costs a b c d) (primary i a b c d) := by
  rw [Checks.admitted,← noRegression,← strict]
  unfold admittedMask weight
  split
  · rename_i h
    simp [extract,h]
  · rename_i h
    simp [h]

theorem ratio (i : Id) (a b c d : Pair) :
    (targetMask a b c d).testBit i.val = true ↔
      pick i 1000 1000 100 100 * (pick i a b c d).trial ≤ (pick i a b c d).base := by
  rw [targetMask,extract]
  simp only [pick]
  split <;> simp only [meets,decide_eq_true_eq]

structure Support where
  elapsed : Bool
  memory : Bool
  resolved : Bool
  deriving DecidableEq

def accepted (s : Support) : UInt64 := if s.resolved then 15 else 13
def fragile (s : Support) : UInt64 :=
  (if s.elapsed then 0 else 1) ||| (if s.memory then 0 else 2)
def preference (s : Support) (word : UInt64) := word &&& accepted s &&& (~~~fragile s)
def targets (s : Support) (word : UInt64) := word &&& accepted s
def enabled (i : Id) (word : UInt64) := word.toNat.testBit i.val
def evidence (s : Support) (i : Id) :=
  pick i s.elapsed (s.memory && s.resolved) true true
def visible (s : Support) (i : Id) := pick i true s.resolved true true

theorem acceptedBits : ∀ (i : Id) (e m r : Bool),
    enabled i (accepted ⟨e,m,r⟩) = visible ⟨e,m,r⟩ i := by decide +kernel

theorem filteredBits : ∀ (i : Id) (e m r : Bool),
    (enabled i (accepted ⟨e,m,r⟩) && enabled i (~~~fragile ⟨e,m,r⟩)) =
      evidence ⟨e,m,r⟩ i := by decide +kernel

theorem selectBit (i : Id) (s : Support) (word : UInt64) :
    enabled i (preference s word) = (enabled i word && evidence s i) := by
  cases s with
  | mk e m r =>
    rw [← filteredBits i e m r]
    simp only [preference,enabled,UInt64.toNat_and,Nat.testBit_and,Bool.and_assoc]

theorem targetBit (i : Id) (s : Support) (word : UInt64) :
    enabled i (targets s word) = (enabled i word && visible s i) := by
  cases s with
  | mk e m r =>
    rw [← acceptedBits i e m r]
    simp only [targets,enabled,UInt64.toNat_and,Nat.testBit_and]

def decideRoute (s : Support) (i : Id) : Result → Option (Bool × Bool)
  | some [(.num,x),(.num,y)] => some (enabled i (preference s x),enabled i (targets s y))
  | _ => none

def Verdict (a b c d : Pair) (s : Support) (i : Id) (chosen met : Bool) : Prop :=
  (chosen = true ↔ Checks.admitted (costs a b c d) (primary i a b c d) ∧ evidence s i = true) ∧
  (met = true ↔ pick i 1000 1000 100 100 * (pick i a b c d).trial ≤ (pick i a b c d).base ∧
     visible s i = true)

theorem verdict (a b c d : Pair) (s : Support) (i : Id) :
    ∃ x y, decideRoute s i (answer a b c d) = some (x,y) ∧ Verdict a b c d s i x y := by
  have small : admittedMask a b c d < UInt64.size :=
    Nat.lt_of_le_of_lt (cap _ _) (bounded _ _ _ _)
  have size : targetMask a b c d < UInt64.size := bounded _ _ _ _
  rw [answer,decideRoute,selectBit,targetBit]
  refine ⟨_,_,rfl,?_⟩
  simp only [Verdict,Bool.and_eq_true,enabled,nat small,nat size,improved,ratio,and_self]

theorem rule {p : Packet} (valid : check p = some ()) (source : parseJob p.job = some graph)
    {ρ : Inputs} (ok : Legal ρ) (s : Support) (i : Id) :
    ∃ x y, decideRoute s i (invoke p ρ) = some (x,y) ∧
      decideRoute s i (meaning p ρ) = some (x,y) ∧
      Verdict (pair ρ 0 1) (pair ρ 2 3) (pair ρ 4 5) (pair ρ 6 7) s i x y := by
  rw [(correct valid source ok).1,(correct valid source ok).2]
  obtain ⟨x,y,res,both⟩ := verdict (pair ρ 0 1) (pair ρ 2 3) (pair ρ 4 5) (pair ρ 6 7) s i
  exact ⟨x,y,res,res,both⟩

end Selector

run_cmd Rewards.audit [``Selector.extract,``Selector.bounded,``Selector.noRegression,
  ``Selector.strict,``Selector.improved,``Selector.ratio,``Selector.acceptedBits,
  ``Selector.filteredBits,``Selector.selectBit,``Selector.targetBit,``Selector.verdict,
  ``Selector.rule]
