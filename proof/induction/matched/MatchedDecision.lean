import MatchedGuard

namespace MatchedBridge

open Book
open Book.Matched (admit projected aligned)

abbrev Fault := Nat × Nat

def position (s : Store) (es : List Event) :=
  (compactRun (projected s) es).findIdx? fun r => decide (r = failed)

def refusal (a : Authority) (s : Store) (rev es : List Event) : Option Fault :=
  if es = [] then some (4,0) else
  match scan a s.balance s.writes es with
  | some i => some (18,i)
  | none =>
    if rev ≠ s.log then some (19,0)
    else if s.log.length + es.length > limit then some (26,0)
    else (position s es).map (7,·)

variable {s : Store} {rev es : List Event} {a : Authority} {i : Nat} {f : Fault}

theorem position_none : position s es = none ↔ failed ∉ compactRun (projected s) es := by
  simp [position,List.findIdx?_eq_none_iff]
  exact ⟨fun h mem => h _ mem rfl,fun no x mem eq => no (eq ▸ mem)⟩

theorem position_first (h : position s es = some i) :
    let rs := (run s.snapshot es).2
    ∃ bound : i < rs.length, rs[i] = failed ∧ ∀ j : Nat, ∀ _ : j < i, rs[j] ≠ failed := by
  rw [position,← retirement_sound (aligned s)] at h
  obtain ⟨bound,atIndex,pre⟩ := List.findIdx?_eq_some_iff_getElem.mp h
  exact ⟨bound,of_decide_eq_true atIndex,fun j lt eq => pre j lt (decide_eq_true eq)⟩

theorem no_refusal : refusal a s rev es = none ↔
    s.log.length + es.length ≤ limit ∧ admit a s rev es := by
  rw [refusal]
  by_cases empty : es = []
  · simp [admit,empty]
  rw [ite_eq_right empty]
  cases check : scan a s.balance s.writes es with
  | some i =>
    have no : ¬ Within a s.balance s.writes es := by rw [← scan_none,check]; simp
    simp only [admit]
    exact iff_of_false (by simp) (fun h => no ⟨h.2.2.2.2.1,h.2.2.2.2.2.1,h.2.2.2.2.2.2.1⟩)
  | none =>
    obtain ⟨count,debit,permitted⟩ := scan_none.mp check
    by_cases stale : rev ≠ s.log
    · simp [admit,stale]
    rw [ite_eq_right stale]
    by_cases overflow : s.log.length + es.length > limit
    · simp [overflow,Nat.not_le.mpr overflow]
    have fits : es.length ≤ limit := by omega
    have fresh : rev = s.log := Decidable.byContradiction stale
    simp [admit,overflow,position_none,fresh,empty,fits,count,debit]
    exact ⟨fun h => ⟨Nat.le_of_not_gt overflow,permitted,h⟩,fun h => h.2.2⟩

theorem decision :
    (Book.Matched.append a s rev es).2 = (refusal a s rev es).isNone := by
  simp only [Book.Matched.append,← no_refusal]
  cases refusal a s rev es <;> rfl

theorem rejected (bad : refusal a s rev es = some f) : Book.Matched.append a s rev es = (s,false) := by
  simp [Book.Matched.append,← no_refusal,bad]

theorem scope_index : refusal a s rev es = some (18,i) ↔ Cut a s.balance s.writes es i := by
  rw [cut_iff,refusal]
  by_cases empty : es = []
  · simp [empty,scan]
  rw [ite_eq_right empty]
  cases check : scan a s.balance s.writes es with
  | some j => simp
  | none =>
    cases pos : position s es <;> by_cases stale : rev ≠ s.log <;>
      by_cases overflow : s.log.length + es.length > limit <;> simp [stale,overflow]

theorem stale_version (ne : es ≠ []) (within : Within a s.balance s.writes es)
    (stale : rev ≠ s.log) : refusal a s rev es = some (19,0) := by
  simp [refusal,ne,scan_none.mpr within,stale]

theorem capacity (ne : es ≠ []) (within : Within a s.balance s.writes es)
    (overflow : s.log.length + es.length > limit) : refusal a s s.log es = some (26,0) := by
  simp [refusal,ne,scan_none.mpr within,overflow]

theorem state_index (bad : refusal a s rev es = some (7,i)) :
    Within a s.balance s.writes es ∧ rev = s.log ∧ s.log.length + es.length ≤ limit ∧
    let rs := (run s.snapshot es).2
    ∃ bound : i < rs.length, rs[i] = failed ∧ ∀ j : Nat, ∀ _ : j < i, rs[j] ≠ failed := by
  rw [refusal] at bad
  split at bad
  · simp at bad
  cases check : scan a s.balance s.writes es with
  | some j => simp [check] at bad
  | none =>
    rw [check] at bad
    simp only at bad
    split at bad
    · simp at bad
    rename_i fresh
    split at bad
    · simp at bad
    rename_i fits
    obtain ⟨j,h,eq⟩ := Option.map_eq_some_iff.mp bad
    cases eq
    exact ⟨scan_none.mp check,Decidable.byContradiction fresh,Nat.le_of_not_gt fits,position_first h⟩

end MatchedBridge
