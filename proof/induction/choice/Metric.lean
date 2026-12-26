import Circuit

namespace Selector

open Zyme

def value (n : Nat) : Value := some (UInt64.ofNat n)
def bit (b : Bool) : Value := some b.toUInt64
def weight (b : Bool) (w : Nat) := if b then w else 0

variable {x y : Nat}

theorem nat (h : x < UInt64.size) : (UInt64.ofNat x).toNat = x :=
  Nat.mod_eq_of_lt h

theorem cast (h : x < UInt64.size) : checked x = value x := by
  rw [checked,dite_eq_left h]
  apply congrArg some
  apply UInt64.toNat_inj.mp
  rw [UInt64.toNat_ofNatLT,nat h]

theorem plus (a : x < UInt64.size) (b : y < UInt64.size) (sum : x+y < UInt64.size) :
    applyOp .add (value x) (value y) = value (x+y) := by
  change checked (_ + _) = _
  rw [nat a,nat b,cast sum]

theorem times (a : x < UInt64.size) (b : y < UInt64.size) (prod : x*y < UInt64.size) :
    applyOp .mul (value x) (value y) = value (x*y) := by
  change checked (_ * _) = _
  rw [nat a,nat b,cast prod]

theorem greater (a : x < UInt64.size) (b : y < UInt64.size) :
    applyOp .ge (value x) (value y) = bit (decide (y ≤ x)) := by
  change some (decide (UInt64.ofNat y ≤ UInt64.ofNat x)).toUInt64 = _
  simp only [bit,UInt64.le_iff_toNat_le,nat a,nat b]

theorem saturate (a : x < UInt64.size) (b : y < UInt64.size) :
    applyOp .sat (value x) (value y) = value (x-y) := by
  change some (if UInt64.ofNat x < UInt64.ofNat y then 0 else
    UInt64.ofNat x - UInt64.ofNat y) = _
  have le : UInt64.ofNat y ≤ UInt64.ofNat x ↔ y ≤ x := by
    rw [UInt64.le_iff_toNat_le,nat a,nat b]
  by_cases small : y ≤ x
  · rw [ite_eq_right (UInt64.not_lt.mpr (le.mpr small))]
    apply congrArg some
    apply UInt64.toNat_inj.mp
    rw [UInt64.toNat_sub_of_le _ _ (le.mpr small),nat a,nat b,nat (Nat.lt_of_le_of_lt (Nat.sub_le x y) a)]
  · rw [ite_eq_left (UInt64.lt_iff_toNat_lt.mpr (by rw [nat a,nat b]; omega)),Nat.sub_eq_zero_of_le (Nat.le_of_not_ge small)]
    rfl

theorem divide (a : x < UInt64.size) (b : y < UInt64.size) (positive : 0 < y) :
    applyOp .div (value x) (value y) = value (x/y) := by
  have ne : UInt64.ofNat y ≠ 0 := by
    intro h
    have z := congrArg UInt64.toNat h
    rw [nat b] at z
    exact (Nat.ne_of_gt positive) z
  change (if UInt64.ofNat y = 0 then none else some (UInt64.ofNat x / UInt64.ofNat y)) = _
  rw [ite_eq_right ne]
  apply congrArg some
  apply UInt64.toNat_inj.mp
  rw [UInt64.toNat_div,nat a,nat b,nat (Nat.lt_of_le_of_lt (Nat.div_le_self x y) a)]

theorem gated (b : Bool) (w : Nat) :
    applyOp .gate (bit b) (value w) = value (weight b w) := by
  cases b <;> rfl

theorem both (a b : Bool) : applyOp .and (bit a) (bit b) = bit (a && b) := by
  cases a <;> cases b <;> rfl

structure Pair where
  base : Nat
  trial : Nat
  deriving DecidableEq

def Input (p : Pair) := 0 < p.base ∧ p.base ≤ 1844674407370955 ∧
  0 < p.trial ∧ p.trial ≤ 1844674407370955

def safe (p : Pair) := decide (p.trial ≤ p.base)
def better (p : Pair) (t : Nat) := decide (p.base*t < (p.base-p.trial)*10000)
def meets (p : Pair) (g : Nat) := decide (g*p.trial ≤ p.base)

def reference (p : Pair) (t g w : Nat) : Cell :=
  ⟨bit (safe p),value (p.base-p.trial),value ((p.base-p.trial)*10000),
   value (p.base*t),value (p.base*t+1),bit (better p t),value (p.base/p.trial),bit (meets p g),
   value (weight (better p t) w),value (weight (meets p g) w)⟩

def metric (p : Pair) (t g w : Nat) :=
  cell (.ofNat p.base) (.ofNat p.trial) (.ofNat t) (.ofNat g) (.ofNat w)

theorem calibrated {p : Pair} (legal : Input p) {t g : Nat} (tol : t ≤ 300) (goal : g ≤ 1000)
    (w : Nat) : metric p t g w = reference p t g w := by
  obtain ⟨_,upper,pos,lower⟩ := legal
  have size : UInt64.size = 18446744073709551616 := rfl
  have ax : p.base < UInt64.size := by omega
  have by' : p.trial < UInt64.size := by omega
  have sub : p.base-p.trial < UInt64.size := by omega
  have product : (p.base-p.trial)*10000 < UInt64.size := by omega
  have bound := Nat.mul_le_mul_left p.base tol
  have margin : p.base*t < UInt64.size := by omega
  have cut : p.base*t+1 < UInt64.size := by omega
  have ratio : p.base/p.trial < UInt64.size := Nat.lt_of_le_of_lt (Nat.div_le_self _ _) ax
  have targetEq : decide (g ≤ p.base/p.trial) = meets p g :=
    decide_eq_decide.mpr (Checks.target _ _ _ pos)
  have scaled := times sub (by decide : 10000 < UInt64.size) product
  have same : metric p t g w =
      let a := value p.base
      let b := value p.trial
      let delta := applyOp .sat a b
      let change := applyOp .mul delta (value 10000)
      let margin' := applyOp .mul a (value t)
      let threshold := applyOp .add margin' (value 1)
      let u := applyOp .ge change threshold
      let ratio' := applyOp .div a b
      let v := applyOp .ge ratio' (value g)
      Cell.mk (applyOp .ge a b) delta change margin' threshold u ratio' v
        (applyOp .gate u (value w)) (applyOp .gate v (value w)) := rfl
  rw [same]
  dsimp only
  rw [saturate ax by',scaled,times ax (by omega : t < UInt64.size) margin,
    plus margin (by decide : 1 < UInt64.size) cut,divide ax by' pos,
    greater ax by',greater product cut,greater ratio (by omega : g < UInt64.size),
    targetEq,gated,gated]
  rfl

end Selector

run_cmd Rewards.audit [``Selector.nat,``Selector.cast,``Selector.plus,``Selector.times,
  ``Selector.greater,``Selector.saturate,``Selector.divide,``Selector.gated,
  ``Selector.both,``Selector.calibrated]
