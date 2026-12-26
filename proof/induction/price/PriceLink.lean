import PriceStep

namespace Price

open Zyme

structure Source where
  select : Rows
  accumulate : Rows
  main : Rows

abbrev Caller := List Nat → Rows → Option (Nat × Rows)

def substitute (ids : List Nat) : List Nat → Option (List Nat)
  | [1,x] => some [1,x]
  | [10,i] => some [10,i]
  | [48,i] => do return [48,← ids[i]?]
  | [o,a,b] => do
    guard ((operation o).isSome)
    return [o,← ids[a]?,← ids[b]?]
  | _ => none

def append (call : Caller) (state : List Nat × Rows) (row : List Nat) :
    Option (List Nat × Rows) := do
  let (ids,out) := state
  match row with
  | [12,0,a,b,c] =>
    let (ret,body) ← call [← ids[a]?,← ids[b]?,← ids[c]?] out
    return (ids ++ [ret],body)
  | _ => return (ids ++ [out.length],out ++ [← substitute ids row])

def moduleBody (code : Rows) (call : Caller) : Caller := fun args out => do
  let (ids,body) ← code.foldlM (append call) (args,out)
  guard (ids.length > args.length)
  return (← ids.getLast?,body)

def link (src : Source) : Option Rows := do
  let sel := moduleBody src.select (fun _ _ => none)
  let acc := moduleBody src.accumulate sel
  return (← src.main.foldlM (append acc) ([],[])).2

structure Table where
  code : Rows
  roots : Rows

def execute (t : Table) (ρ : Inputs) : Option (List UInt64) := do
  native ρ (← parsePlan t.code t.roots)

def accepts (src : Source) (p : Packet) (t : Table) : Bool :=
  decide (link src = some p.job) && decide (check p = some ()) &&
  decide (p.code = t.code) && decide (p.roots = t.roots) &&
  decide (parsePlan t.code t.roots = some graph)

def conforms (q : Snapshot.Sample) (t : Table) : Bool :=
  Snapshot.certify q && decide (q.code.map (Snapshot.rewriteReg 3) = t.code) &&
    decide (q.roots = t.roots)

def Linked (src : Source) (p : Packet) (t : Table) : Prop :=
  link src = some p.job ∧ Preserves p ∧
    ∀ ρ, execute t ρ = words (invoke p ρ) ∧ execute t ρ = words (evalDag ρ graph)

def Projected (q : Snapshot.Sample) (t : Table) : Prop :=
  Snapshot.Meaning q ∧
    ∀ ρ, execute t ρ = words (evalDag ρ Snapshot.lowered)

theorem linked {src : Source} {p : Packet} {t : Table} (h : accepts src p t = true) :
    Linked src p t := by
  simp only [accepts,Bool.and_eq_true,decide_eq_true_eq,and_assoc] at h
  obtain ⟨job,ok,c,r,g⟩ := h
  have valid := check_sound p ok
  refine ⟨job,valid,?_⟩
  intro ρ
  rw [implementation valid,meaning,c,r,execute,g]
  simp only [Option.bind_eq_bind,Option.bind_some]
  exact ⟨native_correct price_typed ρ,native_correct price_typed ρ⟩

theorem projected {q : Snapshot.Sample} {t : Table} (h : conforms q t = true) :
    Projected q t := by
  simp only [conforms,Bool.and_eq_true,decide_eq_true_eq,and_assoc] at h
  obtain ⟨ok,c,r⟩ := h
  have valid := Snapshot.sound ok
  refine ⟨valid,?_⟩
  obtain ⟨_,_,_,_,_,plan,_⟩ := valid
  intro ρ
  rw [execute,← c,← r,plan]
  exact native_correct spend_typed ρ

theorem row {src : Source} {p : Packet} {t : Table} (h : Linked src p t)
    (c s x : UInt64) (flag : Bool) :
    execute t (inputs c s x flag) = arithmetic c s x flag ∧
    words (invoke p (inputs c s x flag)) = arithmetic c s x flag := by
  obtain ⟨srcEq,dag⟩ := h.2.2 (inputs c s x flag)
  rw [evaluated] at dag
  exact ⟨dag,srcEq.symm.trans dag⟩

theorem delta {src : Source} {p : Packet} {t : Table} (h : Linked src p t)
    (s : Grouped.Pair) (x : Grouped.Item) (hs : Grouped.fits s) (hx : x.1 < Grouped.limit) :
    unpack (execute t (arg s x)) = Grouped.step s x := by
  rw [(h.2.2 _).2,increment s x hs hx]

def quote (t : Table) (s : Grouped.Pair) (e a : UInt64) : Option (List Nat) :=
  let ρ := Snapshot.provide
    (Snapshot.inject (UInt64.ofNat s.1) (UInt64.ofNat s.2) e) 3 a
  (execute t ρ).map (fun ws => s.1 :: s.2 :: ws.map UInt64.toNat)

theorem quote_exact {q : Snapshot.Sample} {t : Table} (h : Projected q t)
    {s : Grouped.Pair} (hs : Grouped.fits s) (e a : UInt64) :
    quote t s e a = Grouped.spend s e.toNat a.toNat := by
  rw [← Snapshot.priced_exact hs,quote,h.2,Snapshot.priced]
  simp [Snapshot.includePrice,Snapshot.words,words,Option.map_map,Function.comp_def,
    UInt64.toNat_ofNat_of_lt' hs.1,UInt64.toNat_ofNat_of_lt' hs.2]

end Price
