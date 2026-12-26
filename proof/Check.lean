import Closure
import Encoding
import Lean.Data.Json
import Lean.Elab.Command
import Lean.Util.CollectAxioms

open Zyme Lean

run_cmd do
  for n in [``compile_correct, ``operation_roundtrip, ``assemble_sound, ``check_sound, ``replacement, ``extension_set] do
    for ax in ← Lean.collectAxioms n do
      unless [``propext, ``Classical.choice, ``Quot.sound].contains ax do throwError "{n} {ax}"

def array (j : Json) : Option (List Json) := j.getArr?.toOption.map Array.toList

def parseLabel (j : Json) : Option Label := do
  let [k,o,t,e,n,a] ← array j | none
  return (← k.getNat?.toOption, ← o.getNat?.toOption, ← t.getNat?.toOption,
    ← e.getNat?.toOption, ← n.getNat?.toOption, ← (fromJson? a).toOption)

def parse (j : Json) : Option (Packet × Rows) := do
  let [job,src,n,code,roots,nodes,sinks,rows] ← array j | none
  let q : Packet := ⟨← (fromJson? job).toOption, ← (fromJson? src).toOption, ← n.getNat?.toOption,
    ← (fromJson? code).toOption, ← (fromJson? roots).toOption, ← (← array nodes).mapM parseLabel,
    ← (fromJson? sinks).toOption⟩
  return (q, ← (fromJson? rows).toOption)

def failureAt (ρ : Inputs) (plan : List Node) : Option Nat := do
  let mut state := {}
  for (n, i) in plan.zipIdx do
    match node (strict ρ) state n with
    | some s => state := s
    | none => return i
  none

def outputJson : Ty × UInt64 → Json
  | (.num, x) => toJson [0, x.toNat]
  | (.bit, x) => toJson [toJson 5, toJson (x != 0)]

def test (q : Packet) (rows : Rows) : Option Json := do
  check q
  let j ← parseJob q.job
  let s ← decode q.src
  let p ← parsePlan q.code q.roots
  let ref := assemble j
  let mut results := #[]
  for row in rows do
    guard (row.length = q.arity)
    let args := (← row.mapM checked).toArray
    let ρ := fun i : UInt8 => args[i.toNat]?.getD 0
    let result := evalDag ρ j
    guard (evalStack ρ s = result ∧ evalDag ρ p = result)
    match result with
    | some out => results := results.push (toJson [toJson 0, toJson (out.map outputJson)])
    | none => results := results.push (toJson [toJson 7, toJson (← failureAt ρ p)])
  return toJson [toJson ref, toJson results]

def declaration (n : Nat) (q : Packet) (ok : Bool) : String :=
  let fields := [reprStr q.job, reprStr q.src, toString q.arity, reprStr q.code,
    reprStr q.roots, reprStr q.graph, reprStr q.sinks]
  let decl := s!"def p{n} : Packet := ⟨{String.intercalate ", " fields}⟩\n"
  if ok then decl ++ s!"theorem passed{n} : Preserves p{n} := check_sound p{n} (by decide +kernel)"
  else decl ++ s!"theorem rejected{n} : check p{n} = none := by decide +kernel"

def main (args : List String) : IO Unit := do
  let log ← args.head?.mapM fun file => IO.FS.Handle.mk file .write
  if let some h := log then h.putStrLn "import Wire\nopen Zyme"
  let mut n := 0
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  repeat
    let line ← stdin.getLine
    if line.isEmpty then break
    let some (q, rows) := (Json.parse line).toOption.bind parse | throw (IO.userError "0")
    let reply := test q rows
    if let some h := log then h.putStrLn (declaration n q reply.isSome)
    n := n + 1
    stdout.putStrLn (reply.getD Json.null).compress
    stdout.flush
