import Border

namespace Factor

variable {α : Type} {d : Nat → α} {n j p q : Nat}

def Period (word : Nat → α) (len gap : Nat) :=
  0 < gap ∧ gap ≤ len ∧ ∀ i, i+gap < len → word i = word (i+gap)

def Least (word : Nat → α) (len gap : Nat) :=
  Period word len gap ∧ ∀ r, Period word len r → gap ≤ r

theorem distance (h : Border d n j) : Period d n (n-j) := by
  obtain ⟨lt,eq⟩ := h
  exact ⟨by omega,by omega,fun i hi => by rw [eq i (by omega),Nat.add_comm i]⟩

theorem overlap (h : Period d n p) : Border d n (n-p) := by
  obtain ⟨pos,le,eq⟩ := h
  refine ⟨by omega,fun i hi => ?_⟩
  rw [eq i (by omega),show n-(n-p)+i = i+p by omega]

theorem least (h : Best d n j) : Least d n (n-j) := by
  refine ⟨distance h.1,fun r hr => ?_⟩
  have := h.2 _ (overlap hr)
  omega

theorem difference (a : Period d n p) (b : Period d n q) (lt : p < q)
    (room : p+q ≤ n) : Period d n (q-p) := by
  refine ⟨by omega,by omega,fun i hi => ?_⟩
  by_cases early : i+q < n
  · rw [b.2.2 i early,a.2.2 (i+(q-p)) (by omega),show i+(q-p)+p = i+q by omega]
  · have e := a.2.2 (i-p) (by omega)
    have f := b.2.2 (i-p) (by omega)
    rw [show i-p+p = i by omega] at e
    rw [show i-p+q = i+(q-p) by omega] at f
    exact e.symm.trans f

theorem divides (a : Least d n p) (b : Period d n q) (room : p+q ≤ n) :
    p ∣ q := by
  induction q using Nat.strongRecOn with
  | ind q ih =>
    have le := a.2 q b
    by_cases equal : p = q
    · rw [equal]; exact Nat.dvd_refl q
    have pos := a.1.1
    have smaller := difference a.1 b (by omega) room
    have whole := ih (q-p) (by omega) smaller (by omega)
    simpa only [Nat.sub_add_cancel le] using Nat.dvd_add whole (Nat.dvd_refl p)

theorem tiled (a : Least d n p) (b : Period d n q) (proper : q < n) (whole : q ∣ n) :
    p ∣ n := by
  have le := a.2 q b
  have two : q+q ≤ n := by
    obtain ⟨k,eq⟩ := whole
    have many : 2 ≤ k := by
      match k with
      | 0 | 1 => simp at eq; omega
      | _ + 2 => omega
    have := Nat.mul_le_mul_left q many
    rw [Nat.mul_two,←eq] at this
    exact this
  exact Nat.dvd_trans (divides a b (by omega)) whole

structure Cut where
  saved : Nat := 0
  width : Nat := 0
  deriving DecidableEq, Repr

def Cut.span (c : Cut) := c.saved + c.width

def Fits (word : Nat → α) (len : Nat) (c : Cut) :=
  0 < c.saved ∧ c.span ≤ len ∧ Period word c.span c.width ∧ c.width ∣ c.span

def Dominates (winner other : Cut) :=
  other.saved ≤ winner.saved ∧ (other.saved = winner.saved → winner.width ≤ other.width)

def Optimal (word : Nat → α) (len : Nat) (winner : Cut) :=
  (winner = {} ∨ Fits word len winner) ∧
  ∀ c, Fits word len c → Dominates winner c

theorem atEnd (h : Best d n j) {c : Cut} (candidate : Fits d n c) (edge : c.span = n) :
    c.saved ≤ j ∧ n % (n-j) = 0 := by
  obtain ⟨positive,_,per,dvd⟩ := candidate
  rw [edge] at per dvd
  have short := (least h).2 _ per
  have size : c.saved+c.width = n := edge
  exact ⟨by omega,Nat.mod_eq_zero_of_dvd (tiled (least h) per (by omega) dvd)⟩

theorem admitted (h : Best d n j) (pos : 0 < j) (whole : n % (n-j) = 0) :
    Fits d n ⟨j,n-j⟩ := by
  have lt := h.1.1
  have size : (Cut.mk j (n-j)).span = n := Nat.add_sub_of_le (Nat.le_of_lt lt)
  unfold Fits
  rw [size]
  exact ⟨pos,Nat.le_refl _,distance h.1,Nat.dvd_of_mod_eq_zero whole⟩

end Factor

run_cmd Rewards.audit [``Factor.distance,``Factor.overlap,``Factor.least,``Factor.difference,
  ``Factor.divides,``Factor.tiled,``Factor.atEnd,``Factor.admitted]
