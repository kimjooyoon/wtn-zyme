import LaneProof

namespace Lanes

theorem selected (f : α → Option β) (xs : List α) (i : Nat) :
    (retire f i xs).fault = (xs.findIdx? (fun x => (f x).isNone)).map (fun j => i + j) := by
  induction xs generalizing i with
  | nil => rfl
  | cons x xs ih =>
    rw [retire,List.findIdx?_cons]
    cases h : f x with
    | none => rfl
    | some y =>
      change (retire f (i+1) xs).fault = _
      rw [ih]
      simp [Option.map_map,Function.comp_def,Nat.add_comm,Nat.add_left_comm]

def paired : List Zyme.Node :=
  [.slot 0,.slot 1,.bin .add 0 1,.bin .sub 0 1,.root .num 2,.root .num 3]

def failing (op : Bool) (x : Zyme.Inputs) := bad op (x 0) (x 1)

theorem either (x : Zyme.Inputs) :
    (dag paired x).isNone = (failing true x || failing false x) := by
  have add := scalar true (x 0) (x 1)
  have sub := scalar false (x 0) (x 1)
  change Zyme.compute .add (x 0) (x 1) = _ at add
  change Zyme.compute .sub (x 0) (x 1) = _ at sub
  simp [dag,paired,Zyme.evalDag,List.foldlM_cons,Zyme.node,Zyme.strict,Zyme.push,
    Zyme.binary,Zyme.output,Zyme.Op.inputs,Zyme.Op.output,add,failing]
  split <;> simp_all <;> split <;> simp_all

def byOp (xs : List Zyme.Inputs) :=
  (xs.findIdx? (failing true)).orElse (fun _ => xs.findIdx? (failing false))

def byRow (xs : List Zyme.Inputs) := xs.findIdx? (fun x => failing true x || failing false x)

theorem row_first (groups : List (Env 8)) (tail : List Zyme.Inputs) :
    (batch paired 0 groups tail).fault = byRow (inputs groups tail) := by
  simp [batch_eq,selected,either,byRow]

theorem disagreement {p : Zyme.Packet} {s : Sample} {op row : Nat}
    (test : confirmed p s) (graph : plan p = paired)
    (observed : byOp (inputs (s.groups.map load) (s.tail.map lookup)) = some op)
    (expected : byRow (inputs (s.groups.map load) (s.tail.map lookup)) = some row)
    (order : row < op) :
    s.err = some row ∧ s.err ≠ some op ∧
    ∃ pre x post ys, s.args.map lookup = pre ++ x::post ∧ pre.length = row ∧
      pre.mapM (Zyme.invoke p) = some ys ∧ Zyme.invoke p x = none ∧
      s.actual = writeBack words ⟨ys,some row⟩ s.old := by
  have same := test.1.1
  rw [graph,row_first,expected] at same
  have different : byRow (inputs (s.groups.map load) (s.tail.map lookup)) ≠
      byOp (inputs (s.groups.map load) (s.tail.map lookup)) := by
    rw [observed,expected]
    exact fun eq => (Nat.ne_of_lt order) (Option.some.inj eq)
  rw [expected,observed] at different
  exact ⟨same.symm,by rw [← same]; exact different,fault test same.symm⟩

end Lanes
