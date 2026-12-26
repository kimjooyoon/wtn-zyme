import Publish

namespace Adaptive.Witness

open Book

def policy : Program Nat Row := fun u last input =>
  match input with
  | [go,op,who,arg,n,mode] =>
    let extra := if mode = 1 then last[2]?.getD 0 % 17 else if mode = 2 then u else 0
    if go = 0 then none else some (⟨op,who,arg,n+extra⟩,u+1)
  | _ => none

def rows : List Row := [
  [1,2,1,0,10,0],
  [1,0,1,0,0,0],
  [0,4,1,0,0,1],
  [1,4,1,0,1,1],
  [1,7,1,2,2,1],
  [1,5,1,8,0,1],
  [1,6,2,8,0,0],
  [1,6,1,8,0,0],
  [1,4,1,0,0,2],
  [1,1,1,8,0,0]]

def seed : Control Nat := ⟨0,[],0⟩
def outcome := execute step policy {} seed rows

def batch : List Event :=
  [⟨2,1,0,10⟩,⟨7,1,2,2⟩,⟨5,1,8,8⟩,⟨6,1,8,0⟩,⟨4,1,0,5⟩]

def authority : Authority := ⟨fun _ => true,10⟩
def store : Store := ⟨[],25,5⟩

theorem trace :
    outcome.control = ⟨7,[1,0,3,2,0,0,0,0,0,1,5],10⟩ ∧
    outcome.log.map Entry.index = [0,1,3,4,5,6,7,8,9] ∧
    (events outcome.log).map Event.n = [10,0,11,2,8,0,0,5,0] ∧
    writes outcome.log = batch := by decide +kernel

theorem accept :
    (submit authority store [] (writes outcome.log)).2 = true := by decide +kernel

theorem reject :
    (submit authority store [⟨0,1,0,0⟩] batch).2 = false ∧
    (submit authority {store with balance := 24} [] batch).2 = false ∧
    (submit authority {store with writes := 4} [] batch).2 = false ∧
    (submit {authority with stepMax := 9} store [] batch).2 = false ∧
    (submit authority store [] []).2 = false := by decide +kernel

theorem reads_change_control :
    (execute step policy {} seed [[1,0,1,0,0,0]]).control.user ≠ seed.user := by decide +kernel

theorem failure_changes_feedback :
    let before := [[1,2,1,0,10,0]]
    let rejected := [[1,4,1,0,11,0]]
    let later := [[1,2,1,0,1,1]]
    let withFailure := execute step policy {} seed (before ++ rejected ++ later)
    let without := execute step policy {} seed (before ++ later)
    withFailure.control.user = without.control.user ∧
      withFailure.ledger.balance 1 ≠ without.ledger.balance 1 := by decide +kernel

end Adaptive.Witness
