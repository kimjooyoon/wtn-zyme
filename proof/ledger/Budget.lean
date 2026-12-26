import Std

namespace Budget

structure Costs where
  base : Nat
  limit : Nat
  total : Nat
  body : Nat → Nat
  cursor : Nat → Nat
  growing : ∀ {i j}, i ≤ j → body i ≤ body j
  digits : ∀ {i j}, i ≤ j → cursor i ≤ cursor j

def bytes (p : Costs) (i : Nat) :=
  p.base + p.body i + if i = p.total then 0 else p.cursor i

def Best (p : Costs) (start last k : Nat) :=
  start ≤ k ∧ k ≤ last ∧ (k = start ∨ bytes p k ≤ p.limit) ∧
    ∀ i, k < i → i ≤ last → p.limit < bytes p i

theorem stop_safe (p : Costs) {i j last : Nat} (h : p.limit < bytes p i)
    (stop : last < p.total ∨ p.limit < p.base + p.body i)
    (lo : i ≤ j) (hi : j ≤ last) : p.limit < bytes p j := by
  have grow := p.growing lo
  have digit := p.digits lo
  unfold bytes at *
  rcases stop with early | full
  · rw [ite_eq_right (show i ≠ p.total by omega)] at h
    rw [ite_eq_right (show j ≠ p.total by omega)]
    omega
  · omega

def scan (p : Costs) : Nat → Nat → Nat → Nat
  | 0, _, k => k
  | fuel+1, i, k =>
    if bytes p (i+1) ≤ p.limit then scan p fuel (i+1) (i+1)
    else if i+1+fuel < p.total ∨ p.limit < p.base + p.body (i+1) then k
    else scan p fuel (i+1) k

theorem invariant (p : Costs) (start fuel i k : Nat) (prior : Best p start i k) :
    Best p start (i+fuel) (scan p fuel i k) := by
  induction fuel generalizing i k with
  | zero => exact prior
  | succ f ih =>
    obtain ⟨lo, hi, fits, gap⟩ := prior
    rw [show i+(f+1) = i+1+f by omega, scan]
    split
    · rename_i fit
      exact ih (i+1) (i+1) ⟨by omega, Nat.le_refl _, Or.inr fit, by intros; omega⟩
    · rename_i over
      have bad : p.limit < bytes p (i+1) := Nat.lt_of_not_le over
      split
      · rename_i stop
        refine ⟨lo, by omega, fits, ?_⟩
        intro j after last
        by_cases prev : j ≤ i
        · exact gap j after prev
        · exact stop_safe p bad stop (by omega) last
      · apply ih
        refine ⟨lo, by omega, fits, ?_⟩
        intro j after last
        by_cases prev : j ≤ i
        · exact gap j after prev
        · rwa [show j = i+1 by omega]

theorem maximal (p : Costs) (start take : Nat) (valid : start ≤ p.total) :
    Best p start (min (start+take) p.total) (scan p (min take (p.total-start)) start start) := by
  rw [show min (start+take) p.total = start + min take (p.total-start) by omega]
  exact invariant p start _ start start ⟨Nat.le_refl _, Nat.le_refl _, Or.inl rfl, by intros; omega⟩

end Budget
