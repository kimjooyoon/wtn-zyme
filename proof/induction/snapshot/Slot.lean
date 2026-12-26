import Wire

namespace Snapshot

open Zyme

inductive Source where
  | balance
  | expr (n : Node)
  deriving DecidableEq

def resolve (has : UInt64) : Source → Node
  | .balance => .lit has
  | .expr n => n

def project (slot : UInt8) : Source → Node
  | .balance => .slot slot
  | .expr n => n

def provide (ρ : Inputs) (slot : UInt8) (has : UInt64) : Inputs :=
  fun i => if i = slot then has else ρ i

def Fresh (slot : UInt8) (xs : List Source) := Source.expr (.slot slot) ∉ xs

instance (slot : UInt8) (xs : List Source) : Decidable (Fresh slot xs) := by
  unfold Fresh
  infer_instance

theorem single (ρ : Inputs) (has : UInt64) (slot : UInt8) (s : State UInt64)
    (x : Source) (h : x ≠ .expr (.slot slot)) :
    node (strict ρ) s (resolve has x) =
      node (strict (provide ρ slot has)) s (project slot x) := by
  cases x with
  | balance => simp [node,resolve,project,strict,provide]
  | expr n =>
    cases n with
    | slot i =>
      have ne : i ≠ slot := by intro eq; exact h (by rw [eq])
      simp [node,resolve,project,strict,provide,ne]
    | _ => rfl

theorem replace (ρ : Inputs) (has : UInt64) (slot : UInt8) (s : State UInt64)
    {xs : List Source} (h : Fresh slot xs) :
    (xs.map (resolve has)).foldlM (node (strict ρ)) s =
      (xs.map (project slot)).foldlM (node (strict (provide ρ slot has))) s := by
  induction xs generalizing s with
  | nil => rfl
  | cons x xs ih =>
    simp only [Fresh,List.mem_cons,not_or] at h
    rw [List.map_cons,List.map_cons,List.foldlM_cons,List.foldlM_cons,single ρ has slot s x (Ne.symm h.1)]
    cases node (strict (provide ρ slot has)) s (project slot x) with
    | none => rfl
    | some t => exact ih t h.2

theorem substitution (ρ : Inputs) (has : UInt64) {slot : UInt8} {xs : List Source}
    (h : Fresh slot xs) :
    evalDag ρ (xs.map (resolve has)) =
    evalDag (provide ρ slot has) (xs.map (project slot)) := by
  unfold evalDag
  rw [replace ρ has slot _ h]

def sourceReg : List Nat → Option Source
  | [16,0,0] => some .balance
  | row => Source.expr <$> reg row

def sourcePlan (code roots : Rows) : Option (List Source) := do
  return (← code.mapM sourceReg) ++ (← roots.mapM root).map Source.expr

def rewriteReg (slot : UInt8) (row : List Nat) : List Nat :=
  if row = [16,0,0] then [10,slot.toNat,0] else row

theorem parse_reg {row : List Nat} {n : Source} (h : sourceReg row = some n) (slot : UInt8) :
    reg (rewriteReg slot row) = some (project slot n) := by
  unfold rewriteReg
  split
  · rename_i eq
    subst row
    cases h
    change Node.slot <$> byte slot.toNat = some (.slot slot)
    rw [byte,dite_eq_left slot.toNat_lt_size,UInt8.ofNatLT_toNat]
    rfl
  · rename_i ne
    have mapped : Source.expr <$> reg row = some n := by
      unfold sourceReg at h
      split at h
      · contradiction
      · exact h
    obtain ⟨x,hx,rfl⟩ := Option.map_eq_some_iff.mp mapped
    exact hx

theorem parse_code {code : Rows} {xs : List Source}
    (h : code.mapM sourceReg = some xs) (slot : UInt8) :
    (code.map (rewriteReg slot)).mapM reg = some (xs.map (project slot)) := by
  induction code generalizing xs with
  | nil => simp at h; simp [← h]
  | cons row rest ih =>
    simp [Option.bind_eq_some_iff] at h
    obtain ⟨n,hn,tail,ht,rfl⟩ := h
    simp [parse_reg hn slot,ih ht]

theorem parse_project {code roots : Rows} {xs : List Source}
    (h : sourcePlan code roots = some xs) (slot : UInt8) :
    parsePlan (code.map (rewriteReg slot)) roots = some (xs.map (project slot)) := by
  simp [sourcePlan,Option.bind_eq_some_iff] at h
  obtain ⟨nodes,hn,rs,hr,rfl⟩ := h
  simp [parsePlan,parse_code hn slot,hr,Function.comp_def,project]

theorem capture :
    let ρ : Inputs := fun _ => 2
    let xs : List Source := [.balance,.expr (.slot 3),.expr (.bin .add 0 1),.expr (.root .num 2)]
    evalDag ρ (xs.map (resolve 7)) = some [(.num,9)] ∧
    evalDag (provide ρ 3 7) (xs.map (project 3)) = some [(.num,14)] := by decide +kernel

end Snapshot
