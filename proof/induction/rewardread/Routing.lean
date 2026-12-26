import Policy

namespace RewardRead

open Zyme

def bit (b : Bool) : Value := some b.toUInt64

def enabled (x : UInt64) := decide (x ≥ 1)

theorem threshold (x : UInt64) : enabled x = decide (0 < x.toNat) := by
  simp only [enabled,ge_iff_le,UInt64.le_iff_toNat_le,UInt64.toNat_one]
  rfl

theorem increment (n : UInt64) :
    applyOp .add (some (n / 20)) (bit (enabled (n % 20))) = some (charge n) := by
  have eq : (n / 20).toNat + (enabled (n % 20)).toUInt64.toNat = Book.fee n.toNat := by
    rw [threshold,UInt64.toNat_mod,UInt64.toNat_div,show (20 : UInt64).toNat = 20 by rfl]
    by_cases h : 0 < n.toNat % 20
    · rw [decide_eq_true h,show true.toUInt64.toNat = 1 by rfl]
      unfold Book.fee
      omega
    · rw [decide_eq_false h,show false.toUInt64.toNat = 0 by rfl]
      unfold Book.fee
      omega
  change checked _ = _
  rw [eq,← fee_exact]
  simp [checked,UInt64.toNat_lt_size]

theorem subtract (n : UInt64) :
    applyOp .sub (some n) (some (charge n)) = some (net n) := by
  have no : ¬ n < charge n := by
    rw [UInt64.lt_iff_toNat_lt]
    exact Nat.not_lt.mpr (UInt64.le_iff_toNat_le.mp (fee_le n))
  simp [applyOp,compute,no,net]

theorem positive (n : UInt64) :
    applyOp .ge (some (net n)) (some 1) = bit (decide (Book.fee n.toNat < n.toNat)) := by
  change bit (enabled (net n)) = _
  rw [threshold,net,UInt64.toNat_sub_of_le _ _ (fee_le n),fee_exact]
  apply congrArg bit
  rw [Bool.eq_iff_iff,decide_eq_true_eq,decide_eq_true_eq]
  omega

theorem yes (b : Bool) : applyOp .eq (bit b) (some 1) = bit b := by cases b <;> rfl
theorem no (b : Bool) : applyOp .eq (bit b) (some 0) = bit (!b) := by cases b <;> rfl
theorem both (a b : Bool) : applyOp .and (bit a) (bit b) = bit (a && b) := by
  cases a <;> cases b <;> rfl
theorem unit_gate (b : Bool) : applyOp .gate (bit b) (some 1) = bit b := by cases b <;> rfl

def totals (prior : List Value) (n fee amount received denied pending revoked unknown other : Value) :=
  let six := applyOp .gate received (some 6)
  let a := applyOp .add denied pending
  let b := applyOp .add a revoked
  let c := applyOp .add b unknown
  let d := applyOp .add c other
  let st := applyOp .add d six
  let g := applyOp .gate received n
  let f := applyOp .gate received fee
  let v := applyOp .gate received amount
  observe ⟨[],[(.num,v),(.num,f),(.num,g),(.num,st)],v::f::g::st::d::c::b::a::six::prior⟩

def flags (p o r x valid same : Bool) (n : UInt64) :=
  let access := p && o
  let missing := access && !x
  let found := access && x
  let ok := found && valid
  totals [] (some n) (some (charge n)) (some (net n)) (bit (ok && same))
    (bit (p && !o)) (applyOp .gate (bit (missing && !r)) (some 2))
    (applyOp .gate (bit (missing && r)) (some 3))
    (applyOp .gate (bit (found && !valid)) (some 4))
    (applyOp .gate (bit (ok && !same)) (some 5))

theorem flags_exact (p o r x valid same : Bool) (n : UInt64) :
    flags p o r x valid same n = typed (payload (classify p o r x valid same) n) := by
  cases p
  · rfl
  cases o
  · rfl
  cases x
  · cases r <;> rfl
  cases valid
  · rfl
  cases same <;> rfl

theorem checks {x y : State Value} (same : x.outputs = y.outputs)
    (ok : x.checks.all Option.isSome = y.checks.all Option.isSome) : observe x = observe y := by
  simp only [observe,Function.comp_apply,keep,ok]
  split <;> simp [same]

theorem forget (prior : List Value) (ok : prior.all Option.isSome = true)
    (n fee amount received denied pending revoked unknown other : Value) :
    totals prior n fee amount received denied pending revoked unknown other =
    totals [] n fee amount received denied pending revoked unknown other := by
  unfold totals
  apply checks
  · rfl
  · simp only [List.all_cons,List.all_nil,ok]

end RewardRead
