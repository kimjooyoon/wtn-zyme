import Admission

namespace TargetAscii

def digit (n : Nat) : UInt8 := UInt8.ofNat (if n < 10 then n + 48 else n + 87)
def value (b : UInt8) := if b.toNat < 97 then b.toNat - 48 else b.toNat - 87
def encode (x : Bytes) :=
  x.flatMap fun b => [digit (b.toNat / 16),digit (b.toNat % 16)]
def decode : Bytes → Bytes
  | a :: b :: xs => UInt8.ofNat (value a * 16 + value b) :: decode xs
  | _ => []

theorem digit_value {n : Nat} (small : n < 16) : value (digit n) = n := by
  unfold value digit
  rw [UInt8.toNat_ofNat_of_lt' (by
    rw [show UInt8.size = 256 by rfl]
    split <;> omega)]
  split <;> split <;> omega

theorem reversible (xs : Bytes) : decode (encode xs) = xs := by
  induction xs with
  | nil => rfl
  | cons a xs ih =>
    change UInt8.ofNat (value (digit (a.toNat / 16))*16 + value (digit (a.toNat % 16))) ::
      decode (encode xs) = _
    have cap : a.toNat < 256 := a.toNat_lt_size
    rw [digit_value (by omega),digit_value (by omega),ih,
      show a.toNat / 16 * 16 + a.toNat % 16 = a.toNat by omega,UInt8.ofNat_toNat]

theorem raw_distinct (xs ys : Bytes) : encode xs = encode ys ↔ xs = ys := by
  constructor
  · intro same
    simpa only [reversible] using congrArg decode same
  · exact congrArg encode

theorem hex_length (xs : Bytes) : (encode xs).length = 2 * xs.length := by
  induction xs with
  | nil => rfl
  | cons b xs ih =>
    change (encode xs).length + 2 = 2 * (xs.length + 1)
    omega

structure Fields where
  name : Bytes
  who : Bytes
  raw : Bytes

def valid (v1 : Bool) (f : Fields) :=
  admitted v1 500 f.name && admitted v1 100 f.who && !f.raw.isEmpty

def failAt (v1 : Bool) (f : Fields) : Option Nat :=
  if !admitted v1 500 f.name then some 0
  else if !admitted v1 100 f.who then some 1
  else if f.raw.isEmpty then some 2 else none

def suffix (f : Fields) : Bytes :=
  [32] ++ f.name ++ [32] ++ f.who ++ [32] ++ encode f.raw ++ [10]
def proveBytes : Bytes := [112,114,111,118,101]
def claimBytes : Bytes := [99,108,97,105,109]
def width (f : Fields) := 9 + f.name.length + f.who.length + 2 * f.raw.length
def render (f : Fields) := (proveBytes ++ suffix f) ++ (claimBytes ++ suffix f)

def emit (v1 : Bool) (f : Fields) : Except Nat Bytes :=
  match failAt v1 f with
  | none => .ok (render f)
  | some i => .error i

theorem locate (v1 : Bool) (f : Fields) : failAt v1 f = none ↔ valid v1 f = true := by
  unfold failAt valid
  cases admitted v1 500 f.name <;> cases admitted v1 100 f.who <;> cases f.raw.isEmpty <;> decide

theorem emit_iff (v1 : Bool) (f : Fields) (xs : Bytes) :
    emit v1 f = .ok xs ↔ valid v1 f = true ∧ render f = xs := by
  rw [← locate,emit]
  cases failAt v1 f <;> simp

theorem preserves (f : Fields) (xs : Bytes) :
    emit false f = .ok xs ↔ emit true f = .ok xs ∧
      f.name.any high = false ∧ f.who.any high = false := by
  simp only [emit_iff,valid,Bool.and_eq_true,ascii_iff]
  grind

theorem split_offsets (f : Fields) :
    (render f).take (width f) = proveBytes ++ suffix f ∧
    (render f).drop (width f) = claimBytes ++ suffix f ∧
    (render f).length = 2 * width f := by
  have a : (proveBytes ++ suffix f).length = width f := by
    simp [proveBytes,suffix,hex_length,width]
    omega
  have b : (claimBytes ++ suffix f).length = width f := by
    simp [claimBytes,suffix,hex_length,width]
    omega
  unfold render
  rw [← a,List.take_left,List.drop_left,List.length_append,a,b]
  exact ⟨rfl,rfl,by omega⟩

theorem append_only (log : Bytes) (v1 : Bool) (f : Fields) (xs : Bytes)
    (ok : emit v1 f = .ok xs) :
    (log ++ xs).take log.length = log ∧ (log ++ xs).drop log.length = render f := by
  rw [List.take_left,List.drop_left]
  exact ⟨rfl,((emit_iff _ _ _).mp ok).2.symm⟩

end TargetAscii
