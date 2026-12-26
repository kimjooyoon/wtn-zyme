import Native
import SnapshotCheck

namespace Price

open Zyme

def graph : List Node :=
  [.slot 0,.slot 2,.bin .add 0 1,.slot 1,.slot 3,.lit 1,.bin .eq 4 5,.lit 0,
   .bin .gate 6 7,.bin .eq 7 7,.bin .xor 6 9,.bin .gate 10 1,.bin .add 8 11,
   .bin .add 3 12,.root .num 2,.root .num 13]

theorem price_typed : typed [] graph = true := by decide +kernel

theorem spend_typed : typed [] Snapshot.lowered = true := by decide +kernel

def inputs (cost stake amount : UInt64) (flag : Bool) : Inputs :=
  Snapshot.provide (Snapshot.inject cost stake amount) 3 flag.toUInt64

def finish (cost proof zero truth inv charge delta stake : Value) : Result :=
  observe ⟨[],[(.num,stake),(.num,cost)],[stake,delta,charge,inv,truth,zero,proof,cost]⟩

def circuit (c s x f : UInt64) : Result :=
  let cost := applyOp .add (some c) (some x)
  let proof := applyOp .eq (some f) (some 1)
  let zero := applyOp .gate proof (some 0)
  let truth := applyOp .eq (some 0) (some 0)
  let inv := applyOp .xor proof truth
  let charge := applyOp .gate inv (some x)
  let delta := applyOp .add zero charge
  let stake := applyOp .add (some s) delta
  finish cost proof zero truth inv charge delta stake

theorem concrete_price (ρ : Inputs) :
    evalDag ρ graph = circuit (ρ 0) (ρ 1) (ρ 2) (ρ 3) := by
  rw [← dag_observe,Snapshot.strip]
  rfl

theorem zero_add (x : UInt64) :
    applyOp .add (some 0) (some x) = some x := by
  simp [applyOp,compute,checked,x.toNat_lt_size]

def amountDue (x : UInt64) (flag : Bool) := if flag then 0 else x

theorem gates (c s x : UInt64) (flag : Bool) :
    circuit c s x flag.toUInt64 =
    finish (checked (c.toNat+x.toNat)) (some flag.toUInt64) (some 0) (some 1)
      (some (!flag).toUInt64) (some (amountDue x flag)) (some (amountDue x flag))
      (checked (s.toNat+(amountDue x flag).toNat)) := by
  cases flag
  · change finish _ _ _ _ _ _ (applyOp .add (some 0) (some x))
      (applyOp .add (some s) (applyOp .add (some 0) (some x))) = _
    rw [zero_add]
    rfl
  · rfl

def arithmetic (c s x : UInt64) (flag : Bool) : Option (List UInt64) := do
  let cost ← checked (c.toNat + x.toNat)
  let stake ← checked (s.toNat + (amountDue x flag).toNat)
  return [cost,stake]

theorem evaluated (c s x : UInt64) (flag : Bool) :
    words (evalDag (inputs c s x flag) graph) = arithmetic c s x flag := by
  rw [concrete_price]
  change words (circuit c s x flag.toUInt64) = _
  rw [gates,arithmetic]
  cases checked (c.toNat + x.toNat) <;> cases checked (s.toNat + (amountDue x flag).toNat) <;> rfl

def unpack : Option (List UInt64) → Option Grouped.Pair
  | some [a,b] => some (a.toNat,b.toNat)
  | _ => none

def arg (s : Grouped.Pair) (x : Grouped.Item) : Inputs :=
  inputs (UInt64.ofNat s.1) (UInt64.ofNat s.2) (UInt64.ofNat x.1) x.2

theorem increment (s : Grouped.Pair) (x : Grouped.Item)
    (hs : Grouped.fits s) (hx : x.1 < Grouped.limit) :
    unpack (words (evalDag (arg s x) graph)) = Grouped.step s x := by
  have due : (amountDue (UInt64.ofNat x.1) x.2).toNat = Grouped.stake x := by
    simp only [amountDue,Grouped.stake]
    split
    · rfl
    · exact UInt64.toNat_ofNat_of_lt' hx
  rw [arg,evaluated,arithmetic,due,UInt64.toNat_ofNat_of_lt' hx,
    UInt64.toNat_ofNat_of_lt' hs.1,UInt64.toNat_ofNat_of_lt' hs.2]
  have size : Grouped.limit = UInt64.size := rfl
  simp only [checked,Grouped.step,Grouped.fits,Grouped.add,size]
  split <;> split <;> simp_all [unpack]

end Price
