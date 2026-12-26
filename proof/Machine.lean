import Std

namespace Zyme

inductive Ty where
  | num | bit
  deriving DecidableEq

inductive Op where
  | add | sub | mul | ge | min | max | div | rem | eq
  | and | or | sat | dist | gate | xor
  deriving DecidableEq

def Op.inputs : Op → Ty × Ty
  | .and | .or | .xor => (.bit, .bit)
  | .gate => (.bit, .num)
  | _ => (.num, .num)

def Op.output : Op → Ty
  | .ge | .eq | .and | .or | .xor => .bit
  | _ => .num

def checked (n : Nat) : Option UInt64 :=
  if h : n < UInt64.size then some (UInt64.ofNatLT n h) else none

def compute (op : Op) (x y : UInt64) : Option UInt64 :=
  match op with
  | .add => checked (x.toNat + y.toNat)
  | .sub => if x < y then none else some (x - y)
  | .mul => checked (x.toNat * y.toNat)
  | .ge => some (decide (x ≥ y)).toUInt64
  | .min => some (min x y)
  | .max => some (max x y)
  | .div => if y = 0 then none else some (x / y)
  | .rem => if y = 0 then none else some (x % y)
  | .eq => some (decide (x = y)).toUInt64
  | .and => some (x &&& y)
  | .or => some (x ||| y)
  | .sat => some (if x < y then 0 else x - y)
  | .dist => some (max x y - min x y)
  | .gate => some (if x = 1 then y else 0)
  | .xor => some (x ^^^ y)

abbrev Inputs := UInt8 → UInt64
abbrev Value := Option UInt64

def applyOp (op : Op) (x y : Value) : Value := do
  compute op (← x) (← y)

structure Algebra (α : Type) where
  lit : UInt64 → α
  slot : UInt8 → α
  bin : Op → α → α → Option α

def concrete (ρ : Inputs) : Algebra Value where
  lit := some
  slot i := some (ρ i)
  bin op x y := some (applyOp op x y)

inductive Node where
  | lit (x : UInt64)
  | slot (i : UInt8)
  | bin (op : Op) (left right : Nat)
  | root (t : Ty) (id : Nat)
  deriving DecidableEq

inductive Inst where
  | lit (x : UInt64)
  | slot (i : UInt8)
  | pick (depth : Nat)
  | drop
  | bin (op : Op)
  | emit (t : Ty)
  deriving DecidableEq

structure State (α : Type) where
  regs : List (Ty × α) := []
  outputs : List (Ty × α) := []
  checks : List α := []

variable {α : Type}

def push (s : State α) (x : Ty × α) : State α :=
  {s with regs := x :: s.regs}

def binary (m : Algebra α) (s : State α) (op : Op) (x y : Ty × α) : Option (State α) :=
  if (x.1, y.1) = op.inputs then do
    let z ← m.bin op x.2 y.2
    return ⟨(op.output, z) :: s.regs, s.outputs, z :: s.checks⟩
  else none

def output (s : State α) (t : Ty) (x : Ty × α) : Option (State α) :=
  if x.1 = t then some {s with outputs := x :: s.outputs} else none

def node (m : Algebra α) (s : State α) : Node → Option (State α)
  | .lit x => some (push s (.num, m.lit x))
  | .slot i => some (push s (.num, m.slot i))
  | .bin op a b => do
    let x ← s.regs.reverse[a]?
    let y ← s.regs.reverse[b]?
    binary m s op x y
  | .root t a => do output s t (← s.regs.reverse[a]?)

def step (m : Algebra α) (s : State α) : Inst → Option (State α)
  | .lit x => some (push s (.num, m.lit x))
  | .slot i => some (push s (.num, m.slot i))
  | .pick d => do return push s (← s.regs[d]?)
  | .drop => do
    let _ :: r := s.regs | none
    return {s with regs := r}
  | .bin op => do
    let y :: x :: r := s.regs | none
    binary m {s with regs := r} op x y
  | .emit t => do
    let x :: r := s.regs | none
    output {s with regs := r} t x

def depth (n i : Nat) : Nat := if i < n then n - 1 - i else n

def emit (n : Nat) : Node → List Inst
  | .lit x => [.lit x]
  | .slot i => [.slot i]
  | .bin op a b => [.pick (depth n a), .pick (depth n b + 1), .bin op]
  | .root t a => [.pick (depth n a), .emit t]

def next (n : Nat) : Node → Nat
  | .root .. => n
  | _ => n + 1

def lower (n : Nat) : List Node → List Inst
  | [] => []
  | h :: r => emit n h ++ lower (next n h) r

theorem address (r : List α) (i : Nat) : r[depth r.length i]? = r.reverse[i]? := by
  unfold depth
  split
  · exact (List.getElem?_reverse ‹_›).symm
  · rw [List.getElem?_eq_none (by omega), List.getElem?_eq_none (by simp; omega)]

theorem emit_correct (m : Algebra α) (s : State α) (h : Node) :
    (emit s.regs.length h).foldlM (step m) s = node m s h := by
  cases h with
  | bin op a b =>
    simp [emit, node, step, address, push, Option.bind_assoc]
  | root t a =>
    simp [emit, node, step, address, push, Option.bind_assoc]
  | _ => rfl

theorem node_height {m : Algebra α} {s u : State α} {h : Node} (ok : node m s h = some u) :
    u.regs.length = next s.regs.length h := by
  cases h <;> simp [node, binary, output, Option.bind_eq_some_iff] at ok
  all_goals grind [next, push]

theorem lower_correct (m : Algebra α) (code : List Node) (s : State α) :
    (lower s.regs.length code).foldlM (step m) s = code.foldlM (node m) s := by
  induction code generalizing s with
  | nil => rfl
  | cons h tail ih =>
    rw [lower, List.foldlM_append, emit_correct, List.foldlM_cons]
    cases e : node m s h with
    | none => rfl
    | some u => rw [← node_height e]; exact ih u

def compile (code : List Node) : List Inst :=
  lower 0 code ++ List.replicate (code.foldl next 0) .drop

theorem dag_height {m : Algebra α} {s u : State α} {code : List Node}
    (ok : code.foldlM (node m) s = some u) :
    u.regs.length = code.foldl next s.regs.length := by
  induction code generalizing s with
  | nil => cases ok; rfl
  | cons h tail ih =>
    rw [List.foldlM_cons] at ok
    obtain ⟨v, hv, rest⟩ := Option.bind_eq_some_iff.mp ok
    rw [List.foldl_cons, ← node_height hv]
    exact ih rest

theorem discard (m : Algebra α) (s : State α) :
    (List.replicate s.regs.length Inst.drop).foldlM (step m) s = some {s with regs := []} := by
  obtain ⟨r, o, c⟩ := s
  induction r with
  | nil => rfl
  | cons x r ih =>
    rw [List.length_cons, List.replicate_succ, List.foldlM_cons]
    exact ih

theorem compile_correct (m : Algebra α) (code : List Node) :
    (compile code).foldlM (step m) {} =
      (code.foldlM (node m) {}).map (fun s => {s with regs := []}) := by
  rw [compile, List.foldlM_append]
  have e : (lower 0 code).foldlM (step m) {} = code.foldlM (node m) {} :=
    lower_correct m code {}
  rw [e]
  cases h : code.foldlM (node m) {} with
  | none => rfl
  | some s =>
    have len : s.regs.length = code.foldl next 0 := dag_height h
    rw [← len]
    exact discard m s

def strict (ρ : Inputs) : Algebra UInt64 := ⟨id, ρ, compute⟩

def liftRegs (s : State UInt64) : State Value :=
  ⟨s.regs.map (Prod.map id some), s.outputs.map (Prod.map id some), s.checks.map some⟩

def keep (s : State Value) : Option (State Value) :=
  if s.checks.all Option.isSome then some s else none

theorem keep_step (ρ : Inputs) (s : State Value) (i : Inst) :
    (step (concrete ρ) s i).bind keep =
      (keep s).bind fun u => (step (concrete ρ) u i).bind keep := by
  obtain ⟨r, o, c⟩ := s
  cases h : c.all Option.isSome with
  | true => simp [keep, h]
  | false =>
    have bad : none ∈ c := by simpa using h
    cases i <;> simp [step, keep, push, h, Option.bind_assoc]
    all_goals split <;> simp [output, binary, bad, concrete]
    all_goals try split <;> simp [bad]

theorem strict_step (ρ : Inputs) (s : State UInt64) (i : Inst) :
    (step (concrete ρ) (liftRegs s) i).bind keep =
      (step (strict ρ) s i).map liftRegs := by
  obtain ⟨r, o, c⟩ := s
  cases i with
  | lit _ | slot _ => simp [step, keep, liftRegs, push, concrete, strict, Prod.map, List.all_map]
  | pick d =>
    cases h : r[d]? <;> simp [step, keep, liftRegs, push, h, List.all_map]
  | drop =>
    cases r <;> simp [step, keep, liftRegs, List.all_map]
  | emit t =>
    match r with
    | [] => rfl
    | (a, x) :: tail =>
      by_cases h : a = t <;> simp [step, keep, liftRegs, output, h, List.all_map]
  | bin op =>
    match r with
    | [] | [_] => rfl
    | (b, y) :: (a, x) :: tail =>
      by_cases h : (a, b) = op.inputs <;> cases e : compute op x y <;>
        simp [step, concrete, binary, strict, applyOp, keep, liftRegs, h, e, List.all_map]

theorem strict_run (ρ : Inputs) (s : State UInt64) (code : List Inst) :
    (code.foldlM (step (concrete ρ)) (liftRegs s)).bind keep =
      (code.foldlM (step (strict ρ)) s).map liftRegs := by
  rw [← List.reverse_reverse code]
  induction code.reverse with
  | nil => simp [keep, liftRegs, List.all_map]
  | cons x xs ih =>
    rw [List.reverse_cons]
    simp only [List.foldlM_append, List.foldlM_cons, List.foldlM_nil, bind_pure]
    simp only [Option.bind_eq_bind, Option.bind_assoc]
    conv =>
      lhs
      arg 2
      ext u
      rw [keep_step]
    rw [← Option.bind_assoc, ih, Option.bind_map, Option.map_bind]
    simp [Function.comp_def, strict_step]

end Zyme
