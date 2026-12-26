import Replay
import Source

namespace Factor.Examples

open Repack

def event (t : Nat) := decide (t ≠ 4 ∧ t ≠ 5)

def draw : Nat → Bytes
  | 0 => [100,97,121,10]
  | 1 => [115,101,97,115,111,110,10]
  | 2 => [119,105,116,104,100,114,97,119,32,97,108,112,104,97,32,50,49,10]
  | 3 => [119,105,116,104,100,114,97,119,32,97,108,112,104,97,32,50,49,10]
  | 4 => []
  | 5 => []
  | 6 => [103,114,97,110,116,32,97,108,112,104,97,32,50,49,10]
  | 7 => [100,101,112,111,115,105,116,32,97,108,112,104,97,32,50,49,10]
  | _ => []

def encode : Nat → Bytes
  | 0 => [91,53,44,49,55,44,91,93,93]
  | 1 => [91,53,44,49,56,44,91,93,93]
  | 2 => [91,53,44,51,44,91,48,44,49,93,93]
  | 3 => [91,53,44,51,44,91,48,44,51,93,93]
  | 4 => [91,49,44,49,93]
  | 5 => [91,49,44,48,93]
  | 6 => [91,53,44,48,44,91,48,44,49,93,93]
  | 7 => [91,53,44,49,44,91,48,44,51,93,93]
  | _ => []

def measure (v2 : Bool) (xs : List Nat) : List Nat :=
  let n := runLength event xs
  let c := discover event xs
  if v2 ∧ c.saved ≠ 0 then
    let first := ((once xs c).filter event).length - c.width
    [n,c.saved,c.width,first,c.more,if first = 0 then 2 else 4]
  else [n,0,0,0,0,0]

def restored (v2 : Bool) (xs : List Nat) :=
  let c := discover event xs
  if v2 ∧ c.saved ≠ 0 then
    let leaf := once xs c
    parts encode leaf (leaf.drop (leaf.length-c.width)) c.more
  else source encode xs

theorem preserved (v2 : Bool) (xs : List Nat) : restored v2 xs = source encode xs := by
  unfold restored
  dsimp only
  split
  · rename_i h
    exact sourceIdentity encode ((found _ _).mp h.2)
  · rfl

def common : List Nat := [4,5,6,5,7]
def a : List Nat := common ++ List.replicate 16 2
def b : List Nat := common ++ List.replicate 15 2 ++ [3]

theorem counterexample :
    lower event draw 0 0 a = lower event draw 0 0 b ∧
    source encode a ≠ source encode b ∧
    measure true a = [17,15,1,2,15,4] ∧
    measure true b = [17,0,0,0,0,0] := by decide +kernel

theorem noOutputRule :
    ¬ ∃ f : Reply → List Nat, ∀ xs, f (lower event draw 0 0 xs) = measure true xs := by
  rintro ⟨f,h⟩
  have wrong := (h a).symm.trans ((congrArg f counterexample.1).trans (h b))
  rw [counterexample.2.2.1,counterexample.2.2.2] at wrong
  contradiction

end Factor.Examples

run_cmd Rewards.audit [``Factor.Examples.preserved,``Factor.Examples.counterexample,
  ``Factor.Examples.noOutputRule]
