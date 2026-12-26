import HandleAge

namespace Handles

def dense (s : Store α) (offset : Nat) : Refine.Cache α :=
  ⟨offset,(s.queue false).reverse.map Prod.snd⟩

def ordinary (x : Insert α) := if x.1 then none else some x.2

theorem projected_insert {s : Store α} (ok : Valid s) (n : Nat) (x : α) :
    dense (remember s (false,x)) (n + 1) = Refine.push (dense s n) x := by
  simp only [dense,remember,↓reduceIte,
    newest (ok.2 false).1 (positive false),List.map_take,List.map_cons,Refine.push]
  rfl

theorem projected_fold {s : Store α} (ok : Valid s) (n : Nat) (xs : List (Insert α))
    (space : s.serial + xs.length ≤ lastId) :
    dense (xs.foldl remember s) (n + age false xs) =
      Refine.replay (dense s n) (xs.map ordinary) := by
  induction xs generalizing s n with
  | nil => rfl
  | cons x xs ih =>
    rw [List.length_cons] at space
    have v := remember_valid ok (by omega) x
    have limit : (remember s x).serial + xs.length ≤ lastId := by simp only [remember]; omega
    obtain ⟨q,a⟩ := x
    cases q
    · rw [List.foldl_cons,age,ite_eq_left (show false = false from rfl),← Nat.add_assoc,
        ih v (n+1) limit,projected_insert ok]
      rfl
    · simp only [List.foldl_cons,age,Bool.false_eq_true,↓reduceIte,Nat.zero_add]
      rw [ih v n limit]
      rfl

theorem projected {s : Store α} (ok : Valid s) (n : Nat) (events : List (Change α)) :
    dense (run s events) (n + age false (accepted s events)) =
      Refine.replay (dense s n) ((accepted s events).map ordinary) := by
  rw [clip]
  exact projected_fold ok n _ (room ok events)

theorem untouched (s : Store α) (xs : List (Change α))
    (only : ∀ x ∈ xs, ∀ pair, x = some pair → pair.1 = true) :
    (run s xs).queue false = s.queue false := by
  induction xs generalizing s with
  | nil => rfl
  | cons x xs ih =>
    change (run (step s x) xs).queue false = _
    rw [ih _ (fun y h => only y (List.mem_cons_of_mem x h))]
    cases x with
    | none => rfl
    | some x =>
      have q := only (some x) (by simp) x rfl
      rw [step]
      split <;> simp [remember,q]

theorem no_future {s : Store α} (ok : Valid s) {key : Nat} (later : s.serial < key) :
    record s key = none := by
  rw [record,find_hits,List.filter_eq_nil_iff.mpr]
  · rfl
  · intro e he
    have bound : e.1 ≤ s.serial := by
      rcases List.mem_append.mp he with a | b
      · exact ((ok.2 false).2 e a).2
      · exact ((ok.2 true).2 e b).2
    simp [matchesId]
    omega

theorem final_slot {s : Store α} (ok : Valid s) (one : s.serial + 1 = lastId)
    (x : Insert α) (ops : List (Change α)) :
    run (step s (some x)) ops = remember s x ∧
    record (run (step s (some x)) ops) lastId = some (lastId,x.2) := by
  have lt : s.serial < lastId := by omega
  have final : (remember s x).serial = lastId := one
  constructor
  · rw [step,ite_eq_left lt,saturated (Nat.le_of_eq final.symm)]
  · have good := lifetime ok lt x ops
    rw [accepted,final,Nat.sub_self,List.take_zero,age,ite_eq_left (positive x.1),one] at good
    exact good

theorem serial_gap :
    let xs : List (Change Nat) := List.replicate 8 (some (true,0))
    let s : Store Nat := {}
    record (run (step s (some (false,7))) xs) 1 = some (1,7) ∧
      Refine.lookup (Refine.replay (Refine.push ⟨0,[]⟩ 7) (List.replicate 8 (some 0))) 1 = none := by
  decide +kernel

end Handles
