import Cells
import Closure

namespace Portable
open Octets

structure Graph where
  ty : Zyme.Ty
  code : List Cell
  deriving DecidableEq

def Graph.nodes (g : Graph) : List Zyme.Node :=
  g.code.map Cell.node ++ [.root g.ty (g.code.length-1)]

def Graph.eval (g : Graph) (ρ : Zyme.Inputs) := Zyme.evalDag ρ g.nodes

def Graph.slots (g : Graph) := g.code.filterMap fun
  | .arg i => some i
  | _ => none

def static : Zyme.Algebra Unit := ⟨fun _ => (),fun _ => (),fun _ _ _ => some ()⟩

def valid (g : Graph) : Bool :=
  decide (1 ≤ g.code.length ∧ g.code.length ≤ 2048) && decide g.slots.Nodup &&
  (g.nodes.foldlM (Zyme.node static) {}).isSome && Zyme.used g.nodes

theorem valid_iff {g : Graph} : valid g = true ↔
    1 ≤ g.code.length ∧ g.code.length ≤ 2048 ∧ g.slots.Nodup ∧
    (∃ t, g.nodes.foldlM (Zyme.node static) {} = some t) ∧ Zyme.used g.nodes = true := by
  simp only [valid,Bool.and_eq_true,decide_eq_true_eq,Option.isSome_iff_exists,and_assoc]

def width (n : Nat) := if n ≤ 256 then 1 else 2

theorem width_bound {n : Nat} (short : n ≤ 2048) :
    1 ≤ width n ∧ width n ≤ 2 ∧ n ≤ 256 ^ width n := by
  unfold width
  split <;> simp <;> omega

theorem grows {s t : Zyme.State Unit} {r : Cell}
    (ok : Zyme.node static s r.node = some t) : t.regs.length = s.regs.length + 1 := by
  rw [Zyme.node_height ok]
  cases r <;> rfl

theorem prior {s t : Zyme.State Unit} {op : Zyme.Op} {a b : Nat}
    (ok : Zyme.node static s (.bin op a b) = some t) :
    a < s.regs.length ∧ b < s.regs.length := by
  rw [Zyme.node] at ok
  obtain ⟨_,ha,rest⟩ := Option.bind_eq_some_iff.mp ok
  obtain ⟨_,hb,_⟩ := Option.bind_eq_some_iff.mp rest
  obtain ⟨x,_⟩ := List.getElem?_eq_some_iff.mp ha
  obtain ⟨y,_⟩ := List.getElem?_eq_some_iff.mp hb
  simp only [List.length_reverse] at x y
  exact ⟨x,y⟩

theorem refs_fit {w : Nat} {s t : Zyme.State Unit} {rs : List Cell}
    (ok : (rs.map Cell.node).foldlM (Zyme.node static) s = some t)
    (bound : s.regs.length + rs.length ≤ 256 ^ w) : ∀ r ∈ rs, Fits w r := by
  induction rs generalizing s with
  | nil => simp
  | cons r rs ih =>
    rw [List.map_cons,List.foldlM_cons] at ok
    obtain ⟨u,first,rest⟩ := Option.bind_eq_some_iff.mp ok
    have size := grows first
    rw [List.length_cons] at bound
    rw [List.forall_mem_cons]
    refine ⟨?_,ih rest (by omega)⟩
    cases r with
    | lit | arg => trivial
    | bin op a b =>
      have p := prior first
      simp only [Fits]
      omega

theorem precision {g : Graph} (ok : valid g = true) :
    ∀ r ∈ g.code, Fits (width g.code.length) r := by
  obtain ⟨_,short,_,⟨t,yes⟩,_⟩ := valid_iff.mp ok
  rw [Graph.nodes,List.foldlM_append] at yes
  obtain ⟨_,first,_⟩ := Option.bind_eq_some_iff.mp yes
  apply refs_fit first
  simpa using (width_bound short).2.2

theorem cell_size {w : Nat} (hw : w ≤ 2) (r : Cell) :
    1 ≤ (emit w r).length ∧ (emit w r).length ≤ 9 := by
  cases r with
  | lit x => simp only [emit]; split <;> simp [word_size]
  | arg => simp [emit]
  | bin => simp [emit,field_size]; omega

theorem code_size {w : Nat} (hw : w ≤ 2) (rs : List Cell) :
    rs.length ≤ (rs.flatMap (emit w)).length ∧
      (rs.flatMap (emit w)).length ≤ 9 * rs.length := by
  induction rs with
  | nil => simp
  | cons r rs ih =>
    have size := cell_size hw r
    rw [List.flatMap_cons,List.length_append,List.length_cons]
    omega

end Portable
