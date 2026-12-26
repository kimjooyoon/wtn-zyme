import Closure
import Layout

namespace Lanes

abbrev Ix (m : Nat) := Fin (8*m)
abbrev Vec (m : Nat) := Ix m → UInt64

def loc (k : Fin m) (j : Fin 4) (l : Fin 2) : Ix m := ⟨8*k.val + 2*j.val + l.val,by omega⟩

theorem covers (i : Ix m) :
    loc (m := m) ⟨i.val/8,by omega⟩ ⟨(i.val%8)/2,by omega⟩ ⟨i.val%2,by omega⟩ = i := by
  apply Fin.ext
  simp only [loc]
  omega

theorem disjoint {k u : Fin m} {j v : Fin 4} {l w : Fin 2} :
    loc k j l = loc u v w ↔ k = u ∧ j = v ∧ l = w := by
  simp only [loc,Fin.ext_iff]
  omega

def wrapped (add : Bool) (x y : UInt64) := if add then x + y else x - y

def bad (add : Bool) (x y : UInt64) :=
  if add then decide (x + y < x) else decide (x < y)

def kind (add : Bool) : Zyme.Op := if add then .add else .sub

theorem add_bad (x y : UInt64) : x + y < x ↔ ¬ x.toNat + y.toNat < 2^64 := by
  rw [UInt64.lt_iff_toNat_lt,UInt64.toNat_add,
    Layout.carry x.toNat y.toNat x.toNat_lt_size y.toNat_lt_size]
  simp [Layout.checked]

theorem scalar (add : Bool) (x y : UInt64) :
    Zyme.compute (kind add) x y =
      if bad add x y then none else some (wrapped add x y) := by
  cases add with
  | false => simp [kind,bad,wrapped,Zyme.compute]
  | true =>
    simp only [kind,wrapped,bad,ite_true,Zyme.compute,decide_eq_true_eq,add_bad,Zyme.checked]
    by_cases ok : x.toNat + y.toNat < 2^64
    · rw [dite_eq_left ok,ite_eq_right (by omega)]
      exact congrArg some (UInt64.toNat_inj.mp (by rw [UInt64.toNat_ofNatLT,UInt64.toNat_add,
        Nat.mod_eq_of_lt ok]))
    · rw [dite_eq_right ok,ite_eq_left ok]

def mask (invalid : Bool) : UInt64 := if invalid then 18446744073709551615 else 0

def flag (add : Bool) (x y : Vec m) (j : Fin 4) (l : Fin 2) (ks : List (Fin m)) :=
  ks.foldl (fun acc k => acc ||| mask (bad add (x (loc k j l)) (y (loc k j l)))) 0

def total (add : Bool) (x y : Vec m) :=
  let f := fun j l => flag add x y j l (List.finRange m)
  let merge := fun l => (f 0 l ||| f 1 l) ||| (f 2 l ||| f 3 l)
  merge 0 ||| merge 1

theorem mask_zero (b : Bool) : mask b = 0 ↔ b = false := by cases b <;> decide

theorem fold_zero (f : α → UInt64) (ks : List α) (acc : UInt64) :
    ks.foldl (fun z k => z ||| f k) acc = 0 ↔ acc = 0 ∧ ∀ k ∈ ks, f k = 0 := by
  induction ks generalizing acc with
  | nil => simp
  | cons k ks ih => rw [List.foldl_cons,ih,UInt64.or_eq_zero_iff,List.forall_mem_cons,and_assoc]

theorem flag_zero (add : Bool) (x y : Vec m) (j : Fin 4) (l : Fin 2) :
    flag add x y j l (List.finRange m) = 0 ↔
      ∀ k, bad add (x (loc k j l)) (y (loc k j l)) = false := by
  rw [flag,fold_zero (fun k => mask (bad add (x (loc k j l)) (y (loc k j l))))]
  simp [mask_zero,List.mem_finRange]

theorem reduce_zero (f : Fin 4 → Fin 2 → UInt64) :
    (((f 0 0 ||| f 1 0) ||| (f 2 0 ||| f 3 0)) |||
      ((f 0 1 ||| f 1 1) ||| (f 2 1 ||| f 3 1))) = 0 ↔ ∀ j l, f j l = 0 := by
  simp only [UInt64.or_eq_zero_iff]
  constructor
  · rintro ⟨⟨⟨a,b⟩,⟨c,d⟩⟩,⟨⟨e,h⟩,⟨i,k⟩⟩⟩ j l
    have x : j = 0 ∨ j = 1 ∨ j = 2 ∨ j = 3 := by omega
    have y : l = 0 ∨ l = 1 := by omega
    rcases x with rfl|rfl|rfl|rfl <;> rcases y with rfl|rfl <;> assumption
  · intro ok
    simp [ok]

theorem clear (add : Bool) (x y : Vec m) :
    total add x y = 0 ↔ ∀ i, bad add (x i) (y i) = false := by
  unfold total
  dsimp only
  rw [reduce_zero (fun j l => flag add x y j l (List.finRange m))]
  simp only [flag_zero]
  constructor
  · intro pass i
    rw [← covers i]
    exact pass _ _ _
  · intro pass _ _ _
    exact pass _

def checked (add : Bool) (x y : Vec m) : Option (Vec m) :=
  if total add x y = 0 then some (fun i => wrapped add (x i) (y i)) else none

theorem checked_iff {add : Bool} {x y z : Vec m} :
    checked add x y = some z ↔ ∀ i, Zyme.compute (kind add) (x i) (y i) = some (z i) := by
  constructor
  · unfold checked
    split
    · rename_i ok
      intro eq i
      cases eq
      simp [scalar,(clear _ _ _).mp ok i]
    · intro eq; contradiction
  · intro all
    have good : ∀ i, bad add (x i) (y i) = false ∧ wrapped add (x i) (y i) = z i := by
      intro i
      have ok := all i
      rw [scalar] at ok
      split at ok
      · contradiction
      · rename_i no
        exact ⟨by simpa using no,Option.some.inj ok⟩
    rw [checked,ite_eq_left ((clear _ _ _).mpr (fun i => (good i).1))]
    exact congrArg some (funext (fun i => (good i).2))

theorem detected {add : Bool} {x y : Vec m} :
    total add x y ≠ 0 ↔ ∃ i, Zyme.compute (kind add) (x i) (y i) = none := by
  simp [clear,scalar]

end Lanes
