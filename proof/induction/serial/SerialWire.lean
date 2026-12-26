import SerialHistory
import Faults

namespace Handles.Serial

open Octets

def parseRef (xs : Bytes) :=
  if xs.head? = some 207 then none else readUnsigned xs

def packet (key : Nat) := wrap (146 :: 53 :: unsigned key)

def unpack (raw : Bytes) : Option Nat := do
  let (n,body) ← read false 4 raw
  guard (body.length = n)
  let 146 :: 53 :: rest := body | none
  let (key,tail) ← parseRef rest
  guard tail.isEmpty
  return key

theorem canonical {key : Nat} (bound : key ≤ lastId) (tail : Bytes) :
    parseRef (unsigned key ++ tail) = some (key,tail) := by
  have fit : key < 256 ^ 4 := Nat.lt_succ_of_le bound
  have narrow : (unsigned key ++ tail).head? ≠ some 207 := by
    unfold unsigned
    split
    · rename_i small
      rw [List.cons_append,List.head?_cons]
      intro wide
      have eq := congrArg UInt8.toNat (Option.some.inj wide)
      rw [UInt8.toNat_ofNat_of_lt' (by unfold UInt8.size; omega)] at eq
      change key = 207 at eq
      omega
    split
    · simp
    split <;> simp
  rw [parseRef,ite_eq_right narrow,uint_round fit]

theorem roundtrip {key : Nat} (bound : key ≤ lastId) :
    unpack (packet key) = some key := by
  have len : (146 :: 53 :: unsigned key).length < 256 ^ 4 := by
    rw [List.length_cons,List.length_cons]
    have := uint_size key
    omega
  have parsed : parseRef (unsigned key) = some (key,[]) := by simpa using canonical bound []
  rw [unpack,packet,wrap,read_field false len]
  simp [guard,parsed]

theorem unique_packet {i j : Nat} (a : i ≤ lastId) (b : j ≤ lastId)
    (same : packet i = packet j) : i = j := by
  have eq := congrArg unpack same
  rw [roundtrip a,roundtrip b] at eq
  exact Option.some.inj eq

theorem no_trailing (key : Nat) (x : UInt8) (xs : Bytes) :
    unpack (packet key ++ (x :: xs)) = none := by
  have len : (146 :: 53 :: unsigned key).length < 256 ^ 4 := by
    rw [List.length_cons,List.length_cons]
    have := uint_size key
    omega
  rw [unpack,packet,wrap,List.append_assoc,read_field false len]
  simp [guard]

theorem no_uint64 (payload : Bytes) : parseRef (207 :: payload) = none := by
  simp [parseRef]

def refused := wrap [147,255,4,0]

def allocate (n : Nat) := if n < lastId then packet (n+1) else refused

theorem assigned {s : Store Kind} (ok : Valid s) (space : s.serial < lastId) :
    let next := step s (change (some .plain))
    unpack (allocate s.serial) = some next.serial ∧
      record next next.serial = some (next.serial,.plain) := by
  have hits := lifetime ok space (false,Kind.plain) []
  simp only [accepted,List.filterMap_nil,List.take_nil,age,ite_eq_left (positive false)] at hits
  have next : (step s (change (some .plain))).serial = s.serial+1 := by
    change (step s (some (false,Kind.plain))).serial = _
    rw [step,ite_eq_left space]
    rfl
  dsimp only
  rw [allocate,ite_eq_left space,next,roundtrip space]
  exact ⟨rfl,hits⟩

theorem exhausted {s : Store Kind} (stop : s.serial = lastId) (tail : List (Change Kind)) :
    unpackFault (allocate s.serial) = some (4,0) ∧ unpack (allocate s.serial) = none ∧
      run s (change (some .plain) :: tail) = s := by
  rw [stop,allocate,ite_eq_right (Nat.lt_irrefl _)]
  exact ⟨by decide +kernel,by decide +kernel,saturated (Nat.le_of_eq stop.symm) _⟩

end Handles.Serial
