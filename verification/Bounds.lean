import Init

namespace Z4

theorem add_ok (x y limit : Nat) (hy : y ≤ limit) :
    x + y ≤ limit ↔ x ≤ limit - y := by
  omega

theorem carry (x y w : Nat) (hx : x < w) (hy : y < w) :
    (x + y) % w < x ↔ w ≤ x + y := by
  by_cases h : x + y < w
  · rw [Nat.mod_eq_of_lt h]
    omega
  · rw [Nat.mod_eq_sub_mod (by omega : w ≤ x + y)]
    rw [Nat.mod_eq_of_lt (by omega : x + y - w < w)]
    omega

theorem mul_ok (x y limit : Nat) (hx : x ≤ limit) :
    x * y ≤ limit ↔ x ≤ limit / (if y = 0 then 1 else y) := by
  by_cases h : y = 0
  · simp [h, hx]
  · simp only [h, ite_false]
    exact (Nat.le_div_iff_mul_le (Nat.pos_of_ne_zero h)).symm

end Z4
