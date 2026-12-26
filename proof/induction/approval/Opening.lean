import Octets
import Rewards

namespace Approval

open Octets

def header (op : UInt8) (key : Bytes) (n : Nat) :=
  field false 4 (n-4) ++ [147,3,op,198] ++ field true 4 (n-12) ++ key

def segment (xs : Bytes) := (xs.drop 44).take 66
def controls (steps action : Nat) : Bytes := [UInt8.ofNat (steps-1),UInt8.ofNat action]

def promote (key : Bytes) (steps action : Nat) (xs : Bytes) :=
  header 25 key (xs.length+2) ++ (segment xs ++ (controls steps action ++ xs.drop 110))

def restore (key : Bytes) (xs : Bytes) :=
  header 23 key (xs.length-2) ++ (segment xs ++ xs.drop 112)

def Shape (key ledger : Bytes) (orders : Nat) (xs : Bytes) :=
  xs.take 44 = header 23 key xs.length ∧ (xs.drop 76).take 32 = ledger ∧
  value false ((xs.drop 108).take 2) = orders

instance (key ledger : Bytes) (orders : Nat) (xs : Bytes) :
    Decidable (Shape key ledger orders xs) := by unfold Shape; infer_instance

variable {xs key : Bytes} {steps action : Nat}

theorem headerSize (op : UInt8) (valid : key.length = 32) (n : Nat) :
    (header op key n).length = 44 := by
  simp [header,field_size,valid]

theorem framing (op : UInt8) (key tail : Bytes) {n : Nat} (fit : n ≤ 65536) :
    read false 4 (header op key n ++ tail) =
      some (n-4,[147,3,op,198] ++ (field true 4 (n-12) ++ (key ++ tail))) ∧
    read true 4 ((header op key n ++ tail).drop 8) = some (n-12,key ++ tail) := by
  have len : (field false 4 (n-4) ++ [147,3,op,198]).length = 8 := by simp [field_size]
  constructor
  · simp only [header,List.append_assoc]
    apply read_field
    omega
  · rw [header,List.append_assoc,List.append_assoc,←len,List.drop_left]
    apply read_field
    omega

theorem middleSize (size : 119 ≤ xs.length) : (segment xs).length = 66 := by
  rw [segment,List.length_take,List.length_drop]
  omega

theorem promotedSize (pin : key.length = 32) (size : 119 ≤ xs.length) :
    (promote key steps action xs).length = xs.length+2 := by
  simp only [promote,List.length_append,headerSize _ pin,middleSize size,
    controls,List.length_cons,List.length_nil,List.length_drop]
  omega

theorem limits (pin : key.length = 32) (min : 119 ≤ xs.length) (max : xs.length ≤ 65534) :
    121 ≤ (promote key steps action xs).length ∧ (promote key steps action xs).length ≤ 65536 := by
  rw [promotedSize pin min]
  omega

theorem fields (pin : key.length = 32) (size : 119 ≤ xs.length) :
    let wire := promote key steps action xs
    wire.take 44 = header 25 key wire.length ∧ segment wire = segment xs ∧
      (wire.drop 110).take 2 = controls steps action ∧ wire.drop 112 = xs.drop 110 := by
  let top := header 25 key (xs.length+2)
  have first : top.length = 44 := headerSize _ pin _
  have mid := middleSize size
  have two : (controls steps action).length = 2 := rfl
  have drop44 : (promote key steps action xs).drop 44 =
      segment xs ++ (controls steps action ++ xs.drop 110) := by
    rw [promote,←first]
    exact List.drop_left
  have drop110 : (promote key steps action xs).drop 110 = controls steps action ++ xs.drop 110 := by
    rw [show (110:Nat) = 44+66 by rfl,← List.drop_drop,drop44,←mid,List.drop_left,mid]
  dsimp only
  refine ⟨?_,?_,?_,?_⟩
  · rw [promotedSize pin size,promote,←first]
    exact List.take_left
  · rw [segment,drop44,←mid,List.take_left]
  · rw [drop110,←two,List.take_left]
  · rw [show (112:Nat) = 110+2 by rfl,← List.drop_drop,drop110,←two,List.drop_left]

theorem identity {openKey ledger : Bytes} {orders : Nat}
    (pin : key.length = 32) (size : 119 ≤ xs.length) (shape : Shape openKey ledger orders xs) :
    restore openKey (promote key steps action xs) = xs := by
  obtain ⟨_,mid,_,tail⟩ := fields (steps := steps) (action := action) pin size
  rw [restore,promotedSize pin size,Nat.add_sub_cancel,←shape.1,mid,tail,segment]
  rw [show (110:Nat) = 44+66 by rfl,← List.drop_drop,List.take_append_drop,List.take_append_drop]

theorem decodeControls (lo : 2 ≤ steps) (hi : steps ≤ 256) (mode : action ≤ 1) :
    (controls steps action).map UInt8.toNat = [steps-1,action] := by
  simp only [controls,List.map_cons,List.map_nil,UInt8.toNat_ofNat_of_lt' (by omega : steps-1 < 256),
    UInt8.toNat_ofNat_of_lt' (by omega : action < 256)]

theorem controlExact (pin : key.length = 32) (size : 119 ≤ xs.length)
    (lo : 2 ≤ steps) (hi : steps ≤ 256) (mode : action ≤ 1) :
    let wire := promote key steps action xs
    ((wire.drop 110).take 2).map UInt8.toNat = [steps-1,action] ∧ 1 + (steps-1) = steps := by
  dsimp only
  rw [(fields pin size).2.2.1,decodeControls lo hi mode]
  exact ⟨rfl,by omega⟩

end Approval

run_cmd Rewards.audit [``Approval.headerSize,``Approval.framing,``Approval.middleSize,
  ``Approval.promotedSize,``Approval.limits,``Approval.fields,``Approval.identity,
  ``Approval.decodeControls,``Approval.controlExact]
