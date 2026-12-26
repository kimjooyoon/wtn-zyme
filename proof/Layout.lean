import Init

namespace Layout

inductive Expr where
  | arg
  | lit (n : Nat)
  | add (l r : Expr)
  | scale (k : Nat) (e : Expr)

def checked (n : Nat) : Option Nat := if n < 2^64 then some n else none

def eval (x : Nat) : Expr → Option Nat
  | .arg => checked x
  | .lit n => checked n
  | .add l r => (eval x l).bind (fun a => (eval x r).bind (fun b => checked (a + b)))
  | .scale k e => (eval x e).bind (fun a => checked (a * (k + 1)))

def form : Expr → Nat × Nat
  | .arg => (1,0)
  | .lit n => (0,n)
  | .add l r => ((form l).1 + (form r).1, (form l).2 + (form r).2)
  | .scale k e => ((form e).1 * (k + 1), (form e).2 * (k + 1))

theorem add_checked (a b : Nat) :
    (checked a).bind (fun x => (checked b).bind (fun y => checked (x + y))) =
    checked (a + b) := by
  by_cases h : a < 2^64
  · by_cases g : b < 2^64
    · simp [checked,h,g]
    · have hg : ¬ a + b < 2^64 := by omega
      simp [checked,h,g,hg]
  · have hg : ¬ a + b < 2^64 := by omega
    simp [checked,h,hg]

theorem scale_checked (a k : Nat) :
    (checked a).bind (fun x => checked (x * (k+1))) = checked (a * (k+1)) := by
  by_cases h : a < 2^64
  · simp [checked,h]
  · have le := Nat.le_mul_of_pos_right (m:=k+1) a (by omega)
    have hg : ¬ a * (k+1) < 2^64 := by omega
    simp [checked,h,hg]

theorem affine (e : Expr) (x : Nat) :
    eval x e = checked (x * (form e).1 + (form e).2) := by
  induction e with
  | arg | lit => simp [eval, form]
  | add l r ih jh =>
    simp only [eval, ih, jh, add_checked, form, Nat.mul_add]
    rw [Nat.add_add_add_comm]
  | scale k e ih =>
    simp only [eval, ih, scale_checked, form, Nat.add_mul, Nat.mul_assoc]

theorem fused (e : Expr) (x : Nat) :
    eval x e = (checked (x * (form e).1)).bind (fun y => checked (y + (form e).2)) := by
  rw [affine]
  generalize x * (form e).1 = a
  by_cases h : a < 2^64
  · simp [checked,h]
  · have hg : ¬ a + (form e).2 < 2^64 := by omega
    simp [checked,h,hg]

theorem determined (a b c d : Nat)
    (zero : checked b = checked d)
    (one : checked (a + b) = checked (c + d)) (x : Nat) :
    checked (x*a + b) = checked (x*c + d) := by
  by_cases h : x = 0
  · simpa [h]
  by_cases h1 : a + b < 2^64
  · have hb : b < 2^64 := by omega
    by_cases g : c + d < 2^64
    · have hd : d < 2^64 := by omega
      simp [checked,hb,hd] at zero
      simp [checked,h1,g] at one
      have same : a = c := by omega
      rw [zero,same]
    · simp [checked,h1,g] at one
  · have hg : ¬ c + d < 2^64 := by
      intro g
      simp [checked,h1,g] at one
    have hx : 1 ≤ x := by omega
    have l : a ≤ x*a := by simpa using Nat.mul_le_mul_right a hx
    have r : c ≤ x*c := by simpa using Nat.mul_le_mul_right c hx
    have u : ¬ x*a + b < 2^64 := by omega
    have v : ¬ x*c + d < 2^64 := by omega
    simp [checked,u,v]

theorem two_points (p q : Expr) :
    (eval 0 p = eval 0 q ∧ eval 1 p = eval 1 q) ↔
    (∀ x < 2^64, eval x p = eval x q) := by
  constructor
  · rintro ⟨zero,one⟩ x _
    simp only [affine, Nat.zero_mul, Nat.zero_add, Nat.one_mul] at zero one ⊢
    exact determined _ _ _ _ zero one x
  · intro h
    exact ⟨h 0 (by decide), h 1 (by decide)⟩

theorem carry (x y : Nat) (hx : x < 2^64) (hy : y < 2^64) :
    ((x+y) % (2^64) < x) ↔ checked (x+y) = none := by
  by_cases h : x+y < 2^64
  · simp [checked,h,Nat.mod_eq_of_lt h]
  · have e : (x+y) % (2^64) = x+y - 2^64 := by
      rw [Nat.mod_eq_sub_mod (by omega : 2^64 ≤ x+y),Nat.mod_eq_of_lt (by omega)]
    simp [checked,h,e]
    omega

theorem borrow (x y : Nat) :
    (if x < y then none else some (x-y)) = none ↔ x < y := by
  split <;> simp_all

theorem mask (f : α → Bool) (xs : List α) :
    xs.any f = false ↔ ∀ x ∈ xs, f x = false := by
  simp

def write (bank : Nat → α) (slot : Nat) (v : α) : Nat → α :=
  fun k => if k = slot then v else bank k

theorem reuse (values regs : Nat → α) (slot : Nat → Nat) (live : Nat → Prop)
    (dst x y : Nat) (f : α → α → α)
    (hx : regs (slot x) = values x) (hy : regs (slot y) = values y)
    (valid : ∀ i, live i → regs (slot i) = values i)
    (fresh : ∀ i, live i → slot i ≠ slot dst) :
    ∀ i, i = dst ∨ live i →
      write regs (slot dst) (f (regs (slot x)) (regs (slot y))) (slot i) =
      write values dst (f (values x) (values y)) i := by
  intro i hi
  rcases hi with h | h
  · subst i; simp [write,hx,hy]
  · have neq : i ≠ dst := fun e => fresh i h (congrArg slot e)
    simp [write,neq,fresh i h,valid i h]

end Layout
