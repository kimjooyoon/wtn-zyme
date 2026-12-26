import HandleAudit

namespace Handles

def seeded (n : Nat) : Store α := { serial := n }

theorem seeded_valid {n : Nat} (bound : n ≤ lastId) : Valid (α := α) (seeded n) := by
  simp [Valid,seeded,bound]

def window (s : Store α) (q : Bool) (n : Nat) := (s.queue q).reverse.take n

theorem window_insert {a b : Store α} (va : Valid a) (vb : Valid b)
    (eq : a.serial = b.serial) (x : Insert α) (q : Bool) {n : Nat} (size : n ≤ capacity q)
    (prior : window a q (n - if q = x.1 then 1 else 0) =
      window b q (n - if q = x.1 then 1 else 0)) :
    window (remember a x) q n = window (remember b x) q n := by
  by_cases same : q = x.1
  · simp only [window,remember,ite_eq_left same,newest (va.2 q).1 (positive q),
      newest (vb.2 q).1 (positive q),List.take_take,Nat.min_eq_left size,eq]
    cases n with
    | zero => rfl
    | succ m =>
      simp only [window,ite_eq_left same,Nat.add_sub_cancel] at prior
      rw [List.take_succ_cons,List.take_succ_cons,prior]
  · simpa [window,remember,same] using prior

theorem window_fold {a b : Store α} (va : Valid a) (vb : Valid b)
    (eq : a.serial = b.serial) (xs : List (Insert α)) (space : a.serial + xs.length ≤ lastId)
    (q : Bool) {n : Nat} (size : n ≤ capacity q)
    (prior : window a q (n - age q xs) = window b q (n - age q xs)) :
    window (xs.foldl remember a) q n = window (xs.foldl remember b) q n := by
  induction xs generalizing a b with
  | nil => exact prior
  | cons x xs ih =>
    rw [List.length_cons] at space
    have validA := remember_valid va (by omega) x
    have validB := remember_valid vb (by omega) x
    have next : (remember a x).serial = (remember b x).serial := congrArg Nat.succ eq
    have bound : (remember a x).serial + xs.length ≤ lastId := by simp only [remember]; omega
    apply ih validA validB next bound
    apply window_insert va vb eq x q (Nat.le_trans (Nat.sub_le _ _) size)
    rw [Nat.sub_sub,Nat.add_comm (age q xs)]
    exact prior

def filled (n : Nat) (ops : List (Change α)) : Bool :=
  let xs := accepted (seeded n) ops
  decide (capacity false ≤ age false xs ∧ capacity true ≤ age true xs)

theorem seeded_run {s : Store α} (ok : Valid s) {ops : List (Change α)}
    (full : filled s.serial ops = true) :
    run s ops = run (seeded s.serial) ops := by
  have fresh := seeded_valid (α := α) ok.1
  have count : (run s ops).serial = (run (seeded s.serial) ops).serial := by
    rw [serial ok,serial fresh]
    rfl
  have lanes : (run s ops).queue = (run (seeded s.serial) ops).queue := by
    funext q
    have enough : capacity q ≤ age q (accepted s ops) := by
      simp only [filled,decide_eq_true_eq] at full
      cases q
      · exact full.1
      · exact full.2
    have h := window_fold ok fresh rfl _ (room ok ops) q (Nat.le_refl (capacity q))
      (by rw [Nat.sub_eq_zero_of_le enough]; rfl)
    change window ((accepted s ops).foldl remember s) q (capacity q) =
      window ((accepted (seeded s.serial) ops).foldl remember (seeded s.serial)) q (capacity q) at h
    rw [← clip,← clip,window,window,List.take_of_length_le
        (by simpa using ((run_valid ok ops).2 q).1),List.take_of_length_le
        (by simpa using ((run_valid fresh ops).2 q).1)] at h
    exact List.reverse_inj.mp h
  generalize run s ops = left at count lanes ⊢
  generalize run (seeded s.serial) ops = right at count lanes ⊢
  cases left
  cases right
  simp_all only

theorem history_suffix (history ops tail : List (Change α)) (n : Nat)
    (same : (run {} history).serial = n) (full : filled n ops = true) :
    run {} (history ++ ops ++ tail) = run (seeded n) (ops ++ tail) := by
  subst n
  have prior := seeded_run (run_valid empty_valid history) full
  simp only [run,List.foldl_append] at prior ⊢
  rw [prior]

theorem missing_slot :
    let n := lastId - 10
    let s : Store Nat := ⟨n,fun q => if q then [] else [(n,3)]⟩
    let ops : List (Change Nat) :=
      List.replicate 7 (some (false,8)) ++ List.replicate 4 (some (true,9))
    Valid s ∧ (run s ops).serial = lastId ∧
      record (run s ops) n = some (n,3) ∧ record (run (seeded n) ops) n = none := by
  refine ⟨⟨by decide,fun q => ?_⟩,by decide +kernel⟩
  cases q <;> simp [capacity,lastId]

run_cmd Refine.inspectProofs [
  ``seeded_valid,``window_insert,``window_fold,``seeded_run,``history_suffix,``missing_slot]

end Handles
