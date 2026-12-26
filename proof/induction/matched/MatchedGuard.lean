import Matched

namespace MatchedBridge

open Book

def Within (a : Authority) (funds writes : Nat) (es : List Event) :=
  es.length ≤ writes ∧ debit es ≤ funds ∧ ∀ e ∈ es, ScopeOK a e

def Fits (a : Authority) (funds writes : Nat) (e : Event) :=
  ScopeOK a e ∧ e.n ≤ funds ∧ 0 < writes

instance (a : Authority) (funds writes : Nat) (e : Event) : Decidable (Fits a funds writes e) := by
  unfold Fits
  infer_instance

def scan (a : Authority) (funds writes : Nat) : List Event → Option Nat
  | [] => none
  | e :: rest =>
    if Fits a funds writes e then (scan a (funds - e.n) (writes - 1) rest).map Nat.succ
    else some 0

variable {a : Authority} {b w i : Nat} {es : List Event} {e : Event}

theorem within_empty : Within a b w [] := by simp [Within,debit]

theorem within_cons : Within a b w (e::es) ↔
    Fits a b w e ∧ Within a (b-e.n) (w-1) es := by
  simp only [Within,Fits,debit,List.length_cons,List.map_cons,List.sum_cons,List.forall_mem_cons]
  constructor
  · rintro ⟨count,money,head,rest⟩
    exact ⟨⟨head,by omega,by omega⟩,by omega,by omega,rest⟩
  · rintro ⟨⟨head,cost,writes⟩,count,money,rest⟩
    exact ⟨by omega,by omega,head,rest⟩

theorem scan_none : scan a b w es = none ↔ Within a b w es := by
  induction es generalizing b w with
  | nil => exact iff_of_true rfl within_empty
  | cons e es ih =>
    rw [within_cons,scan]
    split
    · rename_i yes
      simp [yes,ih]
    · rename_i no
      simp [no]

def Cut (a : Authority) (b w : Nat) (es : List Event) (i : Nat) :=
  ∃ pre e rest, es = pre ++ e::rest ∧ pre.length = i ∧
    Within a b w pre ∧ ¬ Within a b w (pre ++ [e])

theorem scan_first (bad : scan a b w es = some i) : Cut a b w es i := by
  induction es generalizing b w i with
  | nil => contradiction
  | cons e es ih =>
    rw [scan] at bad
    split at bad
    · rename_i yes
      obtain ⟨j,h,rfl⟩ := Option.map_eq_some_iff.mp bad
      obtain ⟨pre,x,rest,rfl,eq,ok,stop⟩ := ih h
      exact ⟨e::pre,x,rest,rfl,by simp [eq],within_cons.mpr ⟨yes,ok⟩,
        fun later => stop (within_cons.mp later).2⟩
    · rename_i no
      cases bad
      exact ⟨[],e,es,rfl,rfl,within_empty,fun later => no (within_cons.mp later).1⟩

theorem cut_iff : Cut a b w es i ↔ scan a b w es = some i := by
  refine ⟨?_,scan_first⟩
  rintro ⟨pre,x,rest,rfl,rfl,ok,stop⟩
  induction pre generalizing b w with
  | nil =>
    have no : ¬ Fits a b w x := fun h => stop (within_cons.mpr ⟨h,within_empty⟩)
    simp [scan,no]
  | cons e pre ih =>
    obtain ⟨head,valid⟩ := within_cons.mp ok
    have no : ¬ Within a (b-e.n) (w-1) (pre ++ [x]) :=
      fun h => stop (within_cons.mpr ⟨head,h⟩)
    rw [List.cons_append,scan,ite_eq_left head,ih valid no]
    rfl

theorem first_unique (h : Cut a b w es i) (k : Nat) (other : Cut a b w es k) : i = k :=
  Option.some.inj ((cut_iff.mp h).symm.trans (cut_iff.mp other))

end MatchedBridge
