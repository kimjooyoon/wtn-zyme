import Rewards

namespace Factor

variable {α : Type} {d : Nat → α} {n j k : Nat}

def Border (word : Nat → α) (len width : Nat) :=
  width < len ∧ ∀ i, i < width → word i = word (len - width + i)

def Best (word : Nat → α) (len width : Nat) :=
  Border word len width ∧ ∀ k, Border word len k → k ≤ width

def Valid (word : Nat → α) (table : Nat → Nat) (len : Nat) :=
  ∀ i, 0 < i → i ≤ len → Best word i (table i)

theorem base (positive : 0 < n) : Border d n 0 :=
  ⟨positive,fun _ h => (Nat.not_lt_zero _ h).elim⟩

theorem extend : Border d (n+1) (k+1) ↔ Border d n k ∧ d k = d n := by
  constructor
  · rintro ⟨small,eq⟩
    exact ⟨⟨by omega,fun i hi => by simpa only [Nat.add_sub_add_right] using eq i (by omega)⟩,
      by simpa only [show n+1-(k+1)+k = n by omega] using eq k (by omega)⟩
  · rintro ⟨⟨small,eq⟩,last⟩
    refine ⟨by omega,fun i hi => ?_⟩
    by_cases edge : i = k
    · rw [edge,show n+1-(k+1)+k = n by omega,last]
    · rw [Nat.add_sub_add_right,eq i (by omega)]

theorem nested (big : Border d n j) (lt : k < j) :
    Border d j k ↔ Border d n k := by
  obtain ⟨hj,h⟩ := big
  have shift (i : Nat) (hi : i < k) : d (j-k+i) = d (n-k+i) := by
    rw [h (j-k+i) (by omega),show n-j+(j-k+i) = n-k+i by omega]
  exact ⟨fun b => ⟨by omega,fun i hi => (b.2 i hi).trans (shift i hi)⟩,
    fun b => ⟨lt,fun i hi => (b.2 i hi).trans (shift i hi).symm⟩⟩

def Candidates (word : Nat → α) (len atMost : Nat) :=
  Border word len atMost ∧ ∀ k, Border word len k → word k = word len → k ≤ atMost

theorem hit (h : Candidates d n j) (eq : d n = d j) : Best d (n+1) (j+1) := by
  refine ⟨extend.mpr ⟨h.1,eq.symm⟩,fun k hk => ?_⟩
  cases k with
  | zero => omega
  | succ k =>
    obtain ⟨b,e⟩ := extend.mp hk
    exact Nat.succ_le_succ (h.2 k b e)

theorem miss (h : Candidates d n 0) (ne : d n ≠ d 0) : Best d (n+1) 0 := by
  refine ⟨base (by omega),fun k hk => ?_⟩
  cases k with
  | zero => exact Nat.le_refl 0
  | succ k =>
    obtain ⟨b,e⟩ := extend.mp hk
    have : k = 0 := Nat.eq_zero_of_le_zero (h.2 k b e)
    exact (ne (this ▸ e.symm)).elim

theorem fallback (h : Candidates d n j) (ne : d n ≠ d j) (next : Best d j k) :
    Candidates d n k := by
  refine ⟨(nested h.1 next.1.1).mp next.1, fun i b eq => next.2 i ?_⟩
  have small := h.2 i b eq
  have different : i ≠ j := by rintro rfl; exact ne eq.symm
  exact (nested h.1 (by omega : i < j)).mpr b

variable [DecidableEq α]

def seek (word : Nat → α) (table : Nat → Nat) (i : Nat) : Nat → Nat → Nat
  | 0, m => if word i = word m then m+1 else 0
  | fuel+1, m =>
    if word i = word m then m+1 else
      if m = 0 then 0 else seek word table i fuel (table m)

theorem seek_best {table : Nat → Nat} (ok : Valid d table n)
    (fuel : Nat) (h : Candidates d n j) (bound : j ≤ fuel) :
    Best d (n+1) (seek d table n fuel j) := by
  induction fuel generalizing j with
  | zero =>
    have : j = 0 := by omega
    subst j
    rw [seek]
    split
    · exact hit h ‹_›
    · exact miss h ‹_›
  | succ fuel ih =>
    rw [seek]
    by_cases eq : d n = d j
    · rw [ite_eq_left eq]
      exact hit h eq
    rw [ite_eq_right eq]
    split
    · subst j; exact miss h eq
    · have next := ok j (by omega) (Nat.le_of_lt h.1.1)
      exact ih (fallback h eq next) (Nat.le_of_lt_succ (Nat.lt_of_lt_of_le next.1.1 bound))

theorem advance {table : Nat → Nat} (ok : Valid d table n) :
    Best d (n+1) (if n = 0 then 0 else seek d table n n (table n)) := by
  split
  · subst n
    exact ⟨base (by decide),fun _ hk => Nat.le_of_lt_succ hk.1⟩
  · have prev := ok n (by omega) (Nat.le_refl n)
    exact seek_best ok n ⟨prev.1,fun k b _ => prev.2 k b⟩ (Nat.le_of_lt prev.1.1)

end Factor

run_cmd Rewards.audit [``Factor.base,``Factor.extend,``Factor.nested,``Factor.hit,
  ``Factor.miss,``Factor.fallback,``Factor.seek_best,``Factor.advance]
