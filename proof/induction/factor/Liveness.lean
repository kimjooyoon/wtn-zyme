import Replay

namespace Factor

variable {α : Type} {event : α → Bool} {xs : List α} {c : Cut} {x : α} {i : Nat}

def Live (event : α → Bool) (refs : α → List Nat) (body : List α) :=
  ∀ i x, body[i]? = some x →
    (∀ j ∈ refs x, j < i ∧ ∃ y, body[j]? = some y ∧ event y = false) ∧
    (event x = false → ∃ z ∈ body, i ∈ refs z)

theorem cropped (fit : Fits (word xs.reverse) (runLength event xs) c) :
    xs = once xs c ++ Pattern.copies (unit xs c) c.more := by
  rw [retained fit,List.append_assoc]
  exact reconstruct fit

theorem copied {n : Nat} (h : x ∈ Pattern.copies xs n) : x ∈ xs := by
  induction n with
  | zero => contradiction
  | succ n ih =>
    rw [Pattern.copies,List.mem_append] at h
    exact h.elim id ih

theorem members (fit : Fits (word xs.reverse) (runLength event xs) c) :
    x ∈ xs ↔ x ∈ once xs c := by
  constructor
  · intro h
    rw [cropped fit,List.mem_append] at h
    rcases h with kept|later
    · exact kept
    · rw [retained fit,List.mem_append]
      exact Or.inr (copied later)
  · exact List.mem_of_mem_take

theorem index (h : i < (once xs c).length) :
    (once xs c)[i]? = xs[i]? := by
  rw [once,List.length_take] at h
  exact List.getElem?_take_of_lt (by omega)

theorem discarded (fit : Fits (word xs.reverse) (runLength event xs) c)
    (pos : xs[i]? = some x) (late : (once xs c).length ≤ i) : event x = true := by
  rw [cropped fit,List.getElem?_append_right late] at pos
  exact allCommands fit x (copied (List.mem_of_getElem? pos))

theorem slots (fit : Fits (word xs.reverse) (runLength event xs) c)
    (slot : α → Bool) (apart : ∀ y, event y = true → slot y = false) :
    (once xs c).filter slot = xs.filter slot := by
  have empty : (Pattern.copies (unit xs c) c.more).filter slot = [] := by
    apply List.filter_eq_nil_iff.mpr
    intro y hy
    simp [apart y (allCommands fit y (copied hy))]
  exact (congrArg (List.filter slot) (cropped fit)).trans
    (by rw [List.filter_append,empty,List.append_nil]) |>.symm

variable {refs : α → List Nat}

theorem liveLeaf (fit : Fits (word xs.reverse) (runLength event xs) c)
    (live : Live event refs xs) : Live event refs (once xs c) := by
  intro i x pos
  obtain ⟨hi,_⟩ := List.getElem?_eq_some_iff.mp pos
  obtain ⟨edges,used⟩ := live i x ((index hi).symm.trans pos)
  constructor
  · intro j hj
    obtain ⟨lt,y,hy,ok⟩ := edges j hj
    exact ⟨lt,y,(index (Nat.lt_trans lt hi)).trans hy,ok⟩
  · intro non
    obtain ⟨z,hz,seen⟩ := used non
    exact ⟨z,(members fit).mp hz,seen⟩

theorem liveFull (fit : Fits (word xs.reverse) (runLength event xs) c)
    (live : Live event refs (once xs c)) : Live event refs xs := by
  intro i x pos
  by_cases hi : i < (once xs c).length
  · obtain ⟨edges,used⟩ := live i x ((index hi).trans pos)
    constructor
    · intro j hj
      obtain ⟨lt,y,hy,ok⟩ := edges j hj
      exact ⟨lt,y,(index (Nat.lt_trans lt hi)).symm.trans hy,ok⟩
    · intro non
      obtain ⟨z,hz,seen⟩ := used non
      exact ⟨z,(members fit).mpr hz,seen⟩
  · have late := Nat.le_of_not_gt hi
    have seen := (members fit).mp (List.mem_of_getElem? pos)
    obtain ⟨k,hk⟩ := List.getElem?_of_mem seen
    obtain ⟨early,_⟩ := List.getElem?_eq_some_iff.mp hk
    constructor
    · intro j hj
      obtain ⟨lt,y,hy,ok⟩ := (live k x hk).1 j hj
      have before := Nat.lt_trans lt early
      exact ⟨Nat.lt_of_lt_of_le before late,y,(index before).symm.trans hy,ok⟩
    · simp [discarded fit pos late]

theorem liveScan [DecidableEq α] (nonzero : (discover event xs).saved ≠ 0) :
    Live event refs (once xs (discover event xs)) ↔ Live event refs xs :=
  ⟨liveFull ((found _ _).mp nonzero),liveLeaf ((found _ _).mp nonzero)⟩

end Factor

run_cmd Rewards.audit [``Factor.cropped,``Factor.copied,``Factor.members,``Factor.index,
  ``Factor.discarded,``Factor.slots,``Factor.liveLeaf,``Factor.liveFull,``Factor.liveScan]
