import Encoding

namespace Octets

abbrev Bytes := List UInt8

def orient (big : Bool) (xs : Bytes) := if big then xs.reverse else xs

def field (big : Bool) (k n : Nat) : Bytes :=
  orient big ((Zyme.digits k n).map UInt8.ofNat)

def value (big : Bool) (xs : Bytes) : Nat :=
  Zyme.little ((orient big xs).map UInt8.toNat)

def read (big : Bool) (k : Nat) (xs : Bytes) : Option (Nat × Bytes) :=
  if k ≤ xs.length then some (value big (xs.take k),xs.drop k) else none

theorem orient_size (b : Bool) (xs : Bytes) : (orient b xs).length = xs.length := by
  cases b <;> simp [orient]

theorem twice (b : Bool) (xs : Bytes) : orient b (orient b xs) = xs := by
  cases b <;> simp [orient]

theorem digits_size (k n : Nat) : (Zyme.digits k n).length = k := by
  induction k generalizing n <;> simp_all [Zyme.digits]

theorem field_size (b : Bool) (k n : Nat) : (field b k n).length = k := by
  rw [field,orient_size,List.length_map,digits_size]

theorem digits_bytes (k n : Nat) :
    ((Zyme.digits k n).map UInt8.ofNat).map UInt8.toNat = Zyme.digits k n := by
  induction k generalizing n with
  | zero => rfl
  | succ k ih =>
    rw [Zyme.digits,List.map_cons,List.map_cons,ih,
      UInt8.toNat_ofNat_of_lt' (Nat.mod_lt n (show 0 < 256 by decide))]

theorem value_field (b : Bool) {k n : Nat} (h : n < 256 ^ k) :
    value b (field b k n) = n := by
  rw [value,field,twice,digits_bytes,Zyme.digits_correct _ _ h]

theorem little_cons (x : UInt8) (xs : Bytes) :
    Zyme.little ((x::xs).map UInt8.toNat) =
      x.toNat + 256 * Zyme.little (xs.map UInt8.toNat) := rfl

theorem little_bound (xs : Bytes) :
    Zyme.little (xs.map UInt8.toNat) < 256 ^ xs.length := by
  induction xs with
  | nil => decide
  | cons x xs ih =>
    rw [little_cons,List.length_cons,Nat.pow_succ]
    have h : x.toNat < 256 := x.toNat_lt
    omega

theorem value_bound (b : Bool) (xs : Bytes) : value b xs < 256 ^ xs.length := by
  have h := little_bound (orient b xs)
  rw [orient_size] at h
  exact h

theorem digits_little (xs : Bytes) :
    (Zyme.digits xs.length (Zyme.little (xs.map UInt8.toNat))).map UInt8.ofNat = xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    have h : x.toNat < 256 := x.toNat_lt
    rw [little_cons,List.length_cons,Zyme.digits,Nat.add_mul_mod_self_left,Nat.mod_eq_of_lt h,
      Nat.add_mul_div_left _ _ (by decide),Nat.div_eq_of_lt h,Nat.zero_add,
      List.map_cons,UInt8.ofNat_toNat,ih]

theorem field_value (b : Bool) (xs : Bytes) :
    field b xs.length (value b xs) = xs := by
  rw [field,value,← orient_size b xs,digits_little,twice]

theorem read_field (b : Bool) {k n : Nat} (h : n < 256 ^ k) (tail : Bytes) :
    read b k (field b k n ++ tail) = some (n,tail) := by
  have size := field_size b k n
  rw [read,ite_eq_left (by simp only [List.length_append,size]; omega)]
  have take : (field b k n ++ tail).take k = field b k n := by
    simpa only [size] using (List.take_left (l₁ := field b k n) (l₂ := tail))
  have drop : (field b k n ++ tail).drop k = tail := by
    simpa only [size] using (List.drop_left (l₁ := field b k n) (l₂ := tail))
  rw [take,drop,value_field b h]

theorem read_iff {b : Bool} {k n : Nat} {xs tail : Bytes} :
    read b k xs = some (n,tail) ↔ n < 256 ^ k ∧ xs = field b k n ++ tail := by
  constructor
  · intro h
    unfold read at h
    split at h
    · rename_i len
      cases h
      have bound := value_bound b (xs.take k)
      have eq := field_value b (xs.take k)
      rw [List.length_take_of_le len] at bound eq
      exact ⟨bound,by rw [eq,List.take_append_drop]⟩
    · contradiction
  · rintro ⟨h,rfl⟩
    exact read_field b h _

def word (x : UInt64) := field false 8 x.toNat

def readWord (xs : Bytes) : Option (UInt64 × Bytes) := do
  let (n,tail) ← read false 8 xs
  return (UInt64.ofNat n,tail)

theorem word_size (x : UInt64) : (word x).length = 8 := field_size _ _ _

theorem read_word {xs tail : Bytes} {x : UInt64} :
    readWord xs = some (x,tail) ↔ xs = word x ++ tail := by
  constructor
  · intro h
    simp only [readWord,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
    obtain ⟨⟨v,t⟩,hv,eq⟩ := h
    cases eq
    obtain ⟨bound,rfl⟩ := read_iff.mp hv
    rw [word,UInt64.toNat_ofNat_of_lt' bound]
  · intro eq
    rw [eq,word,readWord,read_field false (show x.toNat < 256 ^ 8 from x.toNat_lt_size)]
    simp

end Octets
