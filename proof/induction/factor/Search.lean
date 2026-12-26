import Period

namespace Factor

structure Scan where
  table : Nat → Nat := fun _ => 0
  cut : Cut := {}

def pick (old : Cut) (size border : Nat) :=
  let gap := size - border
  if border > old.saved ∧ size % gap = 0 then Cut.mk border gap else old

def scan {α : Type} [DecidableEq α] (d : Nat → α) : Nat → Scan
  | 0 => {}
  | n+1 =>
    let prev := scan d n
    let next := if n = 0 then 0 else seek d prev.table n n (prev.table n)
    ⟨fun i => if i = n+1 then next else prev.table i,pick prev.cut (n+1) next⟩

variable {α : Type} {d : Nat → α} {n j : Nat} {old c : Cut}

theorem priorBound (opt : Optimal d n old) : old.span ≤ n := by
  rcases opt.1 with rfl | h
  · exact Nat.zero_le n
  · exact h.2.1

theorem pickOptimal (opt : Optimal d n old) (best : Best d (n+1) j) :
    Optimal d (n+1) (pick old (n+1) j) := by
  unfold pick
  dsimp only
  split
  · rename_i yes
    refine ⟨Or.inr (admitted best (by omega) yes.2),fun other usable => ?_⟩
    by_cases ended : other.span = n+1
    · have win := (atEnd best usable ended).1
      unfold Cut.span at ended
      exact ⟨win,fun eq => by dsimp only; omega⟩
    · have before : Fits d n other :=
        ⟨usable.1,Nat.le_of_lt_succ (Nat.lt_of_le_of_ne usable.2.1 ended),usable.2.2⟩
      have less := (opt.2 other before).1
      unfold Dominates
      dsimp only
      omega
  · rename_i no
    refine ⟨?_,fun other usable => ?_⟩
    · exact opt.1.imp_right fun h => ⟨h.1,Nat.le.step h.2.1,h.2.2⟩
    by_cases ended : other.span = n+1
    · obtain ⟨le,whole⟩ := atEnd best usable ended
      have smaller : j ≤ old.saved := Nat.le_of_not_gt (fun gt => no ⟨gt,whole⟩)
      have earlier := priorBound opt
      unfold Cut.span at earlier ended
      unfold Dominates
      omega
    · exact opt.2 other ⟨usable.1,Nat.le_of_lt_succ (Nat.lt_of_le_of_ne usable.2.1 ended),usable.2.2⟩

variable [DecidableEq α]

theorem invariant (d : Nat → α) (n : Nat) :
    Valid d (scan d n).table n ∧ Optimal d n (scan d n).cut := by
  induction n with
  | zero =>
    refine ⟨fun i hi le => by omega,Or.inl rfl,fun c h => ?_⟩
    have small : c.saved + c.width ≤ 0 := h.2.1
    have pos := h.1
    omega
  | succ n ih =>
    have next := advance ih.1
    rw [scan]
    dsimp only
    refine ⟨fun i pos le => ?_,pickOptimal ih.2 next⟩
    by_cases h : i = n+1
    · subst i; simpa only [ite_true] using next
    · simpa only [h,ite_false] using ih.1 i pos (by omega)

theorem maximal (d : Nat → α) (n : Nat) (candidate : Fits d n c) :
    Dominates (scan d n).cut c := (invariant d n).2.2 c candidate

theorem found (d : Nat → α) (n : Nat) :
    (scan d n).cut.saved ≠ 0 ↔ Fits d n (scan d n).cut := by
  constructor
  · intro positive
    rcases (invariant d n).2.1 with h|h
    · rw [h] at positive
      exact (positive rfl).elim
    · exact h
  · exact fun h => Nat.ne_of_gt h.1

theorem absent (d : Nat → α) (n : Nat) :
    (scan d n).cut.saved = 0 ↔ ¬ ∃ c, Fits d n c := by
  constructor
  · rintro zero ⟨c,h⟩
    have le := (maximal d n h).1
    exact Nat.not_lt_of_ge (zero ▸ le) h.1
  · intro empty
    exact Decidable.byContradiction fun h => empty ⟨_,(found d n).mp h⟩

theorem unique (d : Nat → α) (n : Nat) (other : Optimal d n c) :
    (scan d n).cut = c := by
  have opt := (invariant d n).2
  rcases opt.1 with h|h
  · rw [h]
    rcases other.1 with eq|fit
    · exact eq.symm
    · have small := (opt.2 c fit).1
      rw [h] at small
      exact (Nat.not_lt_of_ge small fit.1).elim
  rcases other.1 with eq|fit
  · have small := (other.2 _ h).1
    rw [eq] at small
    exact (Nat.not_lt_of_ge small h.1).elim
  obtain ⟨left,a⟩ := opt.2 _ fit
  obtain ⟨right,b⟩ := other.2 _ h
  have same := Nat.le_antisymm right left
  have width := Nat.le_antisymm (a same.symm) (b same)
  change Cut.mk (scan d n).cut.saved (scan d n).cut.width = Cut.mk c.saved c.width
  rw [same,width]

end Factor

run_cmd Rewards.audit [``Factor.priorBound,``Factor.pickOptimal,``Factor.invariant,``Factor.maximal,
  ``Factor.found,``Factor.absent,``Factor.unique]
