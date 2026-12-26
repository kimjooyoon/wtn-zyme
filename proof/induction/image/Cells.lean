import Octets

namespace Portable
open Octets

inductive Cell where
  | lit (n : UInt64)
  | arg (i : UInt8)
  | bin (op : Zyme.Op) (a b : Nat)
  deriving DecidableEq

def Cell.node : Cell → Zyme.Node
  | .lit x => .lit x
  | .arg i => .slot i
  | .bin op a b => .bin op a b

def Fits (w : Nat) : Cell → Prop
  | .bin _ a b => a < 256 ^ w ∧ b < 256 ^ w
  | _ => True

def emit (w : Nat) : Cell → Bytes
  | .lit x => if x.toNat < 128 then [UInt8.ofNat (128+x.toNat)] else 1 :: word x
  | .arg i => [10,i]
  | .bin op a b => UInt8.ofNat (Zyme.opCode op) :: (field false w a ++ field false w b)

def readCell (w : Nat) : Bytes → Option (Cell × Bytes)
  | [] => none
  | b :: tail =>
    if 128 ≤ b.toNat then some (.lit (UInt64.ofNat (b.toNat-128)),tail)
    else if b.toNat = 1 then do
      let (x,rest) ← readWord tail
      guard (128 ≤ x.toNat)
      return (.lit x,rest)
    else if b.toNat = 10 then
      match tail with
      | [] => none
      | x :: rest => some (.arg x,rest)
    else do
      let f ← Zyme.operation b.toNat
      let (i,rest) ← read false w tail
      let (j,left) ← read false w rest
      return (.bin f i j,left)

theorem opcode (op : Zyme.Op) : 32 ≤ Zyme.opCode op ∧ Zyme.opCode op ≤ 46 := by
  cases op <;> decide

theorem opcode_eq {b : UInt8} {op : Zyme.Op} (ok : Zyme.operation b.toNat = some op) :
    UInt8.ofNat (Zyme.opCode op) = b := by
  have same := (Option.filter_eq_some_iff.mp ok).2
  change (Zyme.opCode op == b.toNat) = true at same
  rw [beq_iff_eq.mp same,UInt8.ofNat_toNat]

theorem read_emit {w : Nat} {r : Cell} (fit : Fits w r) (tail : Bytes) :
    readCell w (emit w r ++ tail) = some (r,tail) := by
  cases r with
  | arg i => rfl
  | lit x =>
    rw [emit]
    split
    · rename_i small
      simp only [List.cons_append,List.nil_append,readCell,
        UInt8.toNat_ofNat_of_lt' (show 128+x.toNat < 256 by omega),
        ite_eq_left (show 128 ≤ 128+x.toNat by omega),Nat.add_sub_cancel_left,UInt64.ofNat_toNat]
    · rename_i big
      have got := read_word.mpr (show word x ++ tail = word x ++ tail from rfl)
      simp [readCell,got,guard,Nat.le_of_not_lt big]
  | bin op a b =>
    obtain ⟨lo,hi⟩ := opcode op
    simp only [Fits] at fit
    rw [emit,List.cons_append,List.append_assoc]; simp only [readCell]; rw [
      UInt8.toNat_ofNat_of_lt' (show Zyme.opCode op < 256 by omega),
      ite_eq_right (by omega),ite_eq_right (by omega),ite_eq_right (by omega)]
    simp [Zyme.operation_roundtrip,read_field false fit.1,read_field false fit.2]

theorem read_canonical {w : Nat} {bytes rest : Bytes} {r : Cell}
    (ok : readCell w bytes = some (r,rest)) : Fits w r ∧ bytes = emit w r ++ rest := by
  cases bytes with
  | nil => contradiction
  | cons b tail =>
    simp only [readCell] at ok
    split at ok
    · rename_i large
      cases ok
      have bound : b.toNat < 256 := b.toNat_lt
      rw [emit,UInt64.toNat_ofNat_of_lt' (show b.toNat-128 < 2^64 by omega),
        ite_eq_left (by omega),Nat.add_sub_of_le large,UInt8.ofNat_toNat]
      exact ⟨trivial,rfl⟩
    split at ok
    · rename_i one
      obtain ⟨⟨x,left⟩,got,more⟩ := Option.bind_eq_some_iff.mp ok
      have exactBytes := read_word.mp got
      simp only [guard] at more
      split at more
      · rename_i big
        cases more
        have id : b = 1 := by rw [← UInt8.ofNat_toNat (x := b),one]; rfl
        rw [id,emit,ite_eq_right (by omega),exactBytes]
        exact ⟨trivial,rfl⟩
      · contradiction
    split at ok
    · rename_i ten
      have id : b = 10 := by rw [← UInt8.ofNat_toNat (x := b),ten]; rfl
      cases tail with
      | nil => contradiction
      | cons x xs =>
        cases ok
        rw [id]
        exact ⟨trivial,rfl⟩
    obtain ⟨op,tag,body⟩ := Option.bind_eq_some_iff.mp ok
    obtain ⟨⟨x,t⟩,fx,body⟩ := Option.bind_eq_some_iff.mp body
    obtain ⟨⟨y,u⟩,fy,done⟩ := Option.bind_eq_some_iff.mp body
    cases done
    obtain ⟨hx,rfl⟩ := read_iff.mp fx
    obtain ⟨hy,rfl⟩ := read_iff.mp fy
    exact ⟨⟨hx,hy⟩,by simp [emit,opcode_eq tag]⟩

def readMany (w : Nat) : Nat → Bytes → Option (List Cell × Bytes)
  | 0, bytes => some ([],bytes)
  | n+1, bytes => do
    let (r,t) ← readCell w bytes
    let (rs,left) ← readMany w n t
    return (r::rs,left)

theorem read_many {w n : Nat} {bytes rest : Bytes} {rs : List Cell} :
    readMany w n bytes = some (rs,rest) ↔
      rs.length = n ∧ (∀ r ∈ rs, Fits w r) ∧ bytes = rs.flatMap (emit w) ++ rest := by
  induction n generalizing bytes rs with
  | zero => cases rs <;> simp [readMany,eq_comm]
  | succ n ih =>
    rw [readMany]
    constructor
    · intro ok
      obtain ⟨⟨x,t⟩,hx,more⟩ := Option.bind_eq_some_iff.mp ok
      obtain ⟨⟨xs,u⟩,hxs,done⟩ := Option.bind_eq_some_iff.mp more
      cases done
      obtain ⟨fit,eq⟩ := read_canonical hx
      obtain ⟨size,all,eq2⟩ := ih.mp hxs
      exact ⟨by simp [size],by simp only [List.forall_mem_cons]; exact ⟨fit,all⟩,by simp [eq,eq2]⟩
    · rintro ⟨len,fit,rfl⟩
      cases rs with
      | nil => contradiction
      | cons x xs =>
        rw [List.flatMap_cons,List.append_assoc,read_emit (fit x (by simp))]
        have tail : readMany w n (xs.flatMap (emit w) ++ rest) = some (xs,rest) := ih.mpr
          ⟨Nat.succ.inj len,fun r h => fit r (by simp [h]),rfl⟩
        simp [tail]

end Portable
