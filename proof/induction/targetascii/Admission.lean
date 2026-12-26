import Rewards

namespace TargetAscii

abbrev Bytes := List UInt8

def plain (b : UInt8) : Bool :=
  decide (b.toNat = 45 ∨ b.toNat = 46 ∨ (48 ≤ b.toNat ∧ b.toNat ≤ 57) ∨
    (65 ≤ b.toNat ∧ b.toNat ≤ 90) ∨ (97 ≤ b.toNat ∧ b.toNat ≤ 122))

def high (b : UInt8) := decide (128 ≤ b.toNat)

def scalar (a b c : UInt8) :=
  (a.toNat - 224)*4096 + (b.toNat - 128)*64 + (c.toNat - 128)

def triple (a b c : UInt8) := decide (
  224 ≤ a.toNat ∧ a.toNat < 240 ∧ 128 ≤ b.toNat ∧ b.toNat < 192 ∧
  128 ≤ c.toNat ∧ c.toNat < 192 ∧ 44032 ≤ scalar a b c ∧ scalar a b c ≤ 55203)

theorem unique_triple {a b c x y z : UInt8} (lhs : triple a b c = true)
    (rhs : triple x y z = true) (same : scalar a b c = scalar x y z) :
    a = x ∧ b = y ∧ c = z := by
  have hl := of_decide_eq_true lhs
  have hr := of_decide_eq_true rhs
  unfold scalar at same
  refine ⟨UInt8.toNat_inj.mp ?_,UInt8.toNat_inj.mp ?_,UInt8.toNat_inj.mp ?_⟩ <;> omega

def legacy : Bytes → Bool
  | [] => true
  | a :: rest => if plain a then legacy rest else match rest with
    | b :: c :: tail => triple a b c && legacy tail
    | _ => false

def admitted (v1 : Bool) (limit : Nat) (xs : Bytes) :=
  decide (0 < xs.length ∧ xs.length ≤ limit) && if v1 then legacy xs else xs.all plain

theorem plain_ascii {b : UInt8} (ok : plain b = true) : b.toNat < 128 := by
  simp only [plain,decide_eq_true_eq] at ok
  omega

theorem compatible (xs : Bytes) :
    xs.all plain = (legacy xs && !(xs.any high)) := by
  induction xs with
  | nil => rfl
  | cons a rest ih =>
    by_cases h : plain a = true
    · have low : high a = false := by simp [high,plain_ascii h]
      unfold legacy
      simp [h,ih,low]
    · cases rest with
      | nil => simp [legacy,h]
      | cons b more =>
        cases more with
        | nil => simp [legacy,h]
        | cons c tail =>
          have imp : triple a b c = true → high a = true := by
            simp only [triple,high,decide_eq_true_eq]
            omega
          cases ht : triple a b c <;> simp [legacy,h,ht]
          simp [imp ht]

theorem ascii_iff (limit : Nat) (xs : Bytes) :
    admitted false limit xs = true ↔ admitted true limit xs = true ∧ xs.any high = false := by
  simp [admitted,compatible,and_assoc]

theorem rejection {b : UInt8} (highByte : 128 ≤ b.toNat) (xs ys : Bytes) (limit : Nat) :
    admitted false limit (xs ++ b :: ys) = false := by
  apply Bool.eq_false_iff.mpr
  intro ok
  have no := ((ascii_iff _ _).mp ok).2
  simp [high,highByte] at no

theorem exact_new (limit : Nat) (xs : Bytes) :
    admitted false limit xs = true ↔
      (0 < xs.length ∧ xs.length ≤ limit) ∧ ∀ b ∈ xs, plain b = true := by
  simp [admitted]

theorem legacy_only {a b c : UInt8} (old : triple a b c = true) (tail : Bytes)
    (ok : legacy tail = true) (limit : Nat) (size : tail.length + 3 ≤ limit) :
    admitted true limit (a :: b :: c :: tail) = true ∧
    admitted false limit (a :: b :: c :: tail) = false := by
  have hi : 128 ≤ a.toNat := by
    have h := of_decide_eq_true old
    omega
  have bad : plain a ≠ true := by
    intro h
    have := plain_ascii h
    omega
  refine ⟨?_,rejection hi [] _ _⟩
  simp [admitted,legacy,bad,old,ok,size]

end TargetAscii
