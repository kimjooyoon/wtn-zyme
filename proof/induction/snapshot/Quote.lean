import Slot

namespace Snapshot

open Zyme

inductive Cmd where
  | owner
  | balance
  | slot (i : UInt8)
  | pick (n : Nat)
  | drop
  | binary (op : Op)
  | emit (t : Ty)
  deriving DecidableEq

def parse : List Nat → Option (List Cmd)
  | [] => some []
  | 2 :: 1 :: 112 :: rest => do return .owner :: (← parse rest)
  | 10 :: i :: rest => do return .slot (← byte i) :: (← parse rest)
  | 11 :: a :: b :: rest => do return .pick (little [a,b]) :: (← parse rest)
  | n :: rest => do
    let c ← match n with
      | 4 => some (Cmd.pick 0)
      | 6 => some .drop
      | 16 => some .balance
      | 48 => some (.emit .num)
      | 54 => some (.emit .bit)
      | _ => Cmd.binary <$> operation n
    return c :: (← parse rest)

inductive Atom where
  | owner
  | cell (ty : Ty) (x : Value)

structure Stack where
  values : List Atom := []
  outputs : List (Ty × Value) := []
  checks : List Value := []

def exec (ρ : Inputs) (has : UInt64) (s : Stack) : Cmd → Option Stack
  | .owner => some {s with values := .owner :: s.values}
  | .balance => do
    let .owner :: rest := s.values | none
    return {s with values := .cell .num (some has) :: rest}
  | .slot i => some {s with values := .cell .num (some (ρ i)) :: s.values}
  | .pick n => do return {s with values := (← s.values[n]?) :: s.values}
  | .drop => do
    let _ :: rest := s.values | none
    return {s with values := rest}
  | .binary op => do
    let .cell b y :: .cell a x :: rest := s.values | none
    guard ((a,b) = op.inputs)
    let z := applyOp op x y
    return ⟨.cell op.output z :: rest,s.outputs,z :: s.checks⟩
  | .emit t => do
    let .cell ty x :: rest := s.values | none
    guard (ty = t)
    return {s with values := rest,outputs := (ty,x) :: s.outputs}

def bytecode (ρ : Inputs) (has : UInt64) (cs : List Cmd) : Result := do
  let s ← cs.foldlM (exec ρ has) {}
  guard s.values.isEmpty
  observe ⟨[],s.outputs,s.checks⟩

def stack : List Cmd :=
  [.owner,.pick 0,.balance,.pick 0,.emit .num,.slot 0,.slot 1,.pick 1,.pick 1,
   .binary .add,.pick 4,.balance,.binary .sat,.emit .num,.drop,.pick 2,.balance,
   .pick 1,.binary .ge,.pick 0,.emit .bit,.slot 2,.pick 3,.pick 1,.binary .sub,
   .pick 3,.binary .min,.pick 2,.pick 1,.binary .gate,.emit .num,.pick 3,.pick 1,
   .binary .sub,.pick 3,.pick 1,.binary .gate,.emit .num,.drop,.drop,.drop,.drop,
   .drop,.drop,.drop]

def quote : List Source :=
  .balance :: [Node.slot 0,.slot 1,.bin .add 1 2,.bin .sat 3 0,.bin .ge 0 1,
    .slot 2,.bin .sub 0 6,.bin .min 7 1,.bin .gate 5 8,.bin .sub 1 8,.bin .gate 5 10,
    .root .num 0,.root .num 4,.root .bit 5,.root .num 9,.root .num 11].map Source.expr

def lowered := quote.map (project 3)

theorem free_slot : Fresh 3 quote := by decide +kernel

theorem strip (s : Option (State Value)) :
    s.bind observe = (s.map (fun v => {v with regs := []})).bind observe := by
  cases s with
  | none => rfl
  | some t =>
    simp only [Option.map_some,Option.bind_some,observe,Function.comp_apply,keep]
    split <;> rfl

theorem stack_graph (ρ : Inputs) (has : UInt64) :
    bytecode ρ has stack = evalDag ρ (quote.map (resolve has)) := by
  rw [← dag_observe,strip]
  rfl

theorem read_slot (ρ : Inputs) (has : UInt64) :
    bytecode ρ has stack = evalDag (provide ρ 3 has) lowered :=
  (stack_graph ρ has).trans (substitution ρ has free_slot)

def run (ρ : Inputs) (has : UInt64) (src : List Nat) : Result := do
  bytecode ρ has (← parse src)

def packed (ρ : Inputs) (has : UInt64) (code roots : Rows) : Result := do
  evalDag (provide ρ 3 has) (← parsePlan (code.map (rewriteReg 3)) roots)

def accepted (src : List Nat) (code roots : Rows) : Bool :=
  src.all (· < 256) && decide (parse src = some stack ∧ sourcePlan code roots = some quote)

theorem compiled {src : List Nat} {code roots : Rows} (valid : accepted src code roots = true)
    (ρ : Inputs) (has : UInt64) :
    run ρ has src = packed ρ has code roots ∧
    run ρ has src = evalDag ρ (quote.map (resolve has)) ∧
    packed ρ has code roots = evalDag (provide ρ 3 has) lowered := by
  simp only [accepted,Bool.and_eq_true,decide_eq_true_eq] at valid
  obtain ⟨_,hs,hg⟩ := valid
  simp only [run,packed,hs,parse_project hg 3,Option.bind_eq_bind,Option.bind_some]
  exact ⟨read_slot _ _,stack_graph _ _,rfl⟩

end Snapshot
