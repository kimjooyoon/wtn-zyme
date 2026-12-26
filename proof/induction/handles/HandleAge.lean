import HandleStore

namespace Handles

def age (q : Bool) : List (Insert α) → Nat
  | [] => 0
  | x::xs => (if q = x.1 then 1 else 0) + age q xs

def recent (s : Store α) (key : Nat) (q : Bool) (n : Nat) :=
  ((s.queue q).reverse.take n).filter (matchesId key)

theorem before_serial {s : Store α} (ok : Valid s) (q : Bool) (n : Nat) :
    recent s (s.serial + 1) q n = [] := by
  apply List.filter_eq_nil_iff.mpr
  intro e mem
  have bound := ((ok.2 q).2 e (List.mem_reverse.mp (List.mem_of_mem_take mem))).2
  simp [matchesId]
  omega

theorem shrink {s : Store α} (ok : Valid s) {key : Nat} (old : key ≤ s.serial)
    (q : Bool) {n : Nat} (size : n ≤ capacity q) (x : Insert α) :
    recent (remember s x) key q n = recent s key q (n - if q = x.1 then 1 else 0) := by
  by_cases same : q = x.1
  · simp only [recent,remember,ite_eq_left same,newest (ok.2 q).1 (positive q),List.take_take,
      Nat.min_eq_left size]
    cases n with
    | zero => rfl
    | succ m =>
      have miss : matchesId key (s.serial+1,x.2) = false := by simp [matchesId]; omega
      simp [miss]
  · simp [recent,remember,same]

theorem aged {s : Store α} (ok : Valid s) {key : Nat} (old : key ≤ s.serial)
    (q : Bool) {n : Nat} (size : n ≤ capacity q) (xs : List (Insert α))
    (space : s.serial + xs.length ≤ lastId) :
    recent (xs.foldl remember s) key q n = recent s key q (n - age q xs) := by
  induction xs generalizing s with
  | nil => simp [age]
  | cons x xs ih =>
    rw [List.length_cons] at space
    have valid := remember_valid ok (show s.serial < lastId by omega) x
    have bound : (remember s x).serial + xs.length ≤ lastId := by simp only [remember]; omega
    rw [List.foldl_cons,ih valid (Nat.le_succ_of_le old) bound,
      shrink ok old q (Nat.le_trans (Nat.sub_le _ _) size),age]
    rw [Nat.sub_sub,Nat.add_comm (age q xs)]

theorem placed {s : Store α} (ok : Valid s) (x : Insert α) (q : Bool)
    {n : Nat} (size : n ≤ capacity q) :
    recent (remember s x) (s.serial+1) q n =
      if q = x.1 ∧ 0 < n then [(s.serial+1,x.2)] else [] := by
  by_cases same : q = x.1
  · simp only [recent,remember,ite_eq_left same,newest (ok.2 q).1 (positive q),List.take_take,
      Nat.min_eq_left size]
    cases n with
    | zero => simp
    | succ m =>
      have prev := before_serial ok q m
      unfold recent at prev
      rw [List.take_succ_cons,List.filter_cons,prev]
      simp [same,matchesId]
  · simpa [recent,remember,same] using before_serial ok q n

theorem room {s : Store α} (ok : Valid s) (ops : List (Change α)) :
    s.serial + (accepted s ops).length ≤ lastId := by
  rw [accepted,List.length_take]
  have := ok.1
  omega

theorem lane {s : Store α} (ok : Valid s) (space : s.serial < lastId)
    (x : Insert α) (ops : List (Change α)) (q : Bool) :
    ((run (remember s x) ops).queue q).filter (matchesId (s.serial+1)) =
      if q = x.1 ∧ age q (accepted (remember s x) ops) < capacity q
      then [(s.serial+1,x.2)] else [] := by
  have next := remember_valid ok space x
  have len := (run_valid next ops).2 q |>.1
  have prior : s.serial+1 ≤ (remember s x).serial := Nat.le_refl _
  have f := aged next prior q (Nat.le_refl _) _ (room next ops)
  rw [← clip,placed ok x q (Nat.sub_le _ _)] at f
  unfold recent at f
  have pos (a b : Nat) : 0 < a - b ↔ b < a := by omega
  rw [List.take_of_length_le (by simpa using len),List.filter_reverse] at f
  simp only [pos] at f
  apply List.reverse_inj.mp
  rw [f]
  split <;> rfl

theorem find_hits (xs : List α) (p : α → Bool) :
    xs.find? p = (xs.filter p).head? := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [List.find?_cons,List.filter_cons,ih]
    cases p x <;> rfl

theorem lifetime {s : Store α} (ok : Valid s) (space : s.serial < lastId)
    (x : Insert α) (ops : List (Change α)) :
    record (run (step s (some x)) ops) (s.serial+1) =
      if age x.1 (accepted (remember s x) ops) < capacity x.1
      then some (s.serial+1,x.2) else none := by
  rw [step,ite_eq_left space,record,find_hits,List.filter_append,lane ok space,lane ok space]
  cases x with
  | mk q a =>
    cases q <;> simp only [Bool.false_eq_true,Bool.true_eq_false,false_and,true_and,
      ↓reduceIte,List.nil_append,List.append_nil] <;> split <;> rfl

end Handles
