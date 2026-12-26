import Validation

namespace Zyme

abbrev Rows := List (List Nat)

def opCode (op : Op) := op.ctorIdx + 32

def operation (n : Nat) : Option Op :=
  [Op.add, .sub, .mul, .ge, .min, .max, .div, .rem, .eq, .and, .or, .sat, .dist, .gate, .xor][n - 32]?
    |>.filter (fun op => opCode op == n)

theorem operation_roundtrip (op : Op) : operation (opCode op) = some op := by
  cases op <;> rfl

def byte (i : Nat) : Option UInt8 :=
  if h : i < UInt8.size then some (UInt8.ofNatLT i h) else none

def jobNode (ids : Array (Option Nat)) : List Nat → Option Node
  | [1, x] => Node.lit <$> checked x
  | [10, i] => Node.slot <$> byte i
  | [48, i] => Node.root .num <$> ids[i]?.join
  | [54, i] => Node.root .bit <$> ids[i]?.join
  | [o, a, b] => do return .bin (← operation o) (← ids[a]?.join) (← ids[b]?.join)
  | _ => none

def parseJob (rows : Rows) : Option (List Node) := do
  let mut ids := #[]
  let mut nextId := 0
  let mut nodes := #[]
  for r in rows do
    let n ← jobNode ids r
    nodes := nodes.push n
    match n with
    | .root .. => ids := ids.push none
    | _ =>
      ids := ids.push (some nextId)
      nextId := nextId + 1
  return nodes.toList

def little (xs : List Nat) := xs.foldr (fun b w => b + 256 * w) 0

def unpack : List Nat → Option (List Inst)
  | [] => some []
  | 1 :: a :: b :: c :: d :: e :: f :: g :: h :: rest => do
    return .lit (← checked (little [a,b,c,d,e,f,g,h])) :: (← unpack rest)
  | 10 :: i :: rest => do return .slot (← byte i) :: (← unpack rest)
  | 11 :: a :: b :: rest => do return .pick (little [a,b]) :: (← unpack rest)
  | o :: rest => do
    let i : Inst ← match o with
      | 4 => some (.pick 0)
      | 6 => some .drop
      | 48 => some (.emit .num)
      | 54 => some (.emit .bit)
      | _ => if o ≥ 128 then some (.lit (UInt64.ofNat (o - 128))) else Inst.bin <$> operation o
    return i :: (← unpack rest)

def decode (src : List Nat) : Option (List Inst) := do
  guard (src.length ≤ 65535 && src.all (· < 256))
  unpack src

def reg : List Nat → Option Node
  | [1, x, 0] => Node.lit <$> checked x
  | [10, i, 0] => Node.slot <$> byte i
  | [o, a, b] => do return .bin (← operation o) a b
  | _ => none

def root : List Nat → Option Node
  | [0, i, 0] => some (.root .num i)
  | [9, i, 0] => some (.root .bit i)
  | _ => none

def parsePlan (code roots : Rows) : Option (List Node) := do
  return (← code.mapM reg) ++ (← roots.mapM root)

def certificate (plan : List Node) : Option Table := do
  let mut t : Table := []
  let mut ids : Array Symbol := #[]
  for n in plan do
    match n with
    | .lit x => ids := ids.push (.lit x)
    | .slot i => ids := ids.push (.slot i)
    | .bin op a b =>
      let r := Rule.mk op (← ids[a]?) (← ids[b]?)
      ids := ids.push (.ref t.length)
      t := r :: t
    | .root .. => pure ()
  return t

abbrev Label := Nat × Nat × Nat × Nat × Nat × List Nat

def label : Node → Label
  | .lit x => (2, 1, 1, 0, x.toNat, [])
  | .slot i => (2, 10, 1, 0, i.toNat, [])
  | .bin op a b => (2, opCode op, if op.output = .num then 1 else 4, 0, 0, [a, b])
  | .root .num i => (3, 0, 1, 0, 0, [i])
  | .root .bit i => (3, 9, 4, 0, 0, [i])

def arity (nodes : List Node) := nodes.foldl (fun k n =>
  match n with
  | .slot i => max k (i.toNat + 1)
  | _ => k) 0

def used (nodes : List Node) : Bool :=
  let count := nodes.foldl next 0
  let refs := nodes.flatMap fun
    | .bin _ a b => [a,b]
    | .root _ i => [i]
    | _ => []
  (List.range count).all (refs.contains ·)

structure Packet where
  job : Rows
  src : List Nat
  arity : Nat
  code : Rows
  roots : Rows
  graph : List Label
  sinks : List Nat

def check (q : Packet) : Option Unit := do
  let j ← parseJob q.job
  let s ← decode q.src
  let p ← parsePlan q.code q.roots
  let t ← certificate p
  guard (q.job.length ≤ 2048)
  guard (used j && used p)
  guard (arity j = q.arity ∧ arity p = q.arity)
  guard (q.graph = p.map label)
  guard (q.sinks = List.range' q.code.length q.roots.length)
  validate t j s p

def Preserves (q : Packet) : Prop :=
  ∃ j s p, parseJob q.job = some j ∧ decode q.src = some s ∧ parsePlan q.code q.roots = some p ∧
    used j = true ∧ used p = true ∧ arity j = q.arity ∧ arity p = q.arity ∧
    q.graph = p.map label ∧ q.sinks = List.range' q.code.length q.roots.length ∧
    ∀ ρ, evalDag ρ j = evalStack ρ s ∧ evalDag ρ j = evalDag ρ p

theorem check_sound (q : Packet) (ok : check q = some ()) : Preserves q := by
  simp [check, Option.bind_eq_some_iff, guard] at ok
  obtain ⟨j, hj, s, hs, p, hp, t, _, _, ⟨uj, up⟩, ⟨aj, ap⟩, hg, hr, h⟩ := ok
  exact ⟨j, s, p, hj, hs, hp, uj, up, aj, ap, hg, hr, validate_sound h⟩

end Zyme
