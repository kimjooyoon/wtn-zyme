import Interleave
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace Lanes

abbrev Row := List UInt64
abbrev Rows := List Row

def lookup (xs : Row) : Zyme.Inputs := fun i => xs[i.toNat]?.getD 0

def load (xs : Rows) : Env 8 := fun i => lookup (xs[i.val]?.getD [])

theorem loaded {xs : Rows} (size : xs.length = 64) : rows (load xs) = xs.map lookup := by
  unfold rows
  apply List.ext_getElem
  · simp [size]
  intro i _ hi
  rw [List.length_map] at hi
  rw [List.getElem_map,List.getElem_finRange,List.getElem_map]
  change lookup (xs[i]?.getD []) = _
  rw [List.getElem?_eq_getElem hi]
  rfl

theorem loaded_all {chunks : List Rows} (ok : ∀ xs ∈ chunks, xs.length = 64) (tail : Rows) :
    inputs (chunks.map load) (tail.map lookup) = (chunks.flatten ++ tail).map lookup := by
  induction chunks with
  | nil => rfl
  | cons xs rest ih =>
    obtain ⟨head,all⟩ := List.forall_mem_cons.mp ok
    change (rows (load xs) ++ (rest.map load).flatMap rows) ++ tail.map lookup = _
    rw [List.append_assoc,loaded head]
    change _ ++ inputs (rest.map load) _ = _
    rw [ih all,List.flatten_cons,List.append_assoc]
    simp only [List.map_append]

def plan (p : Zyme.Packet) := (Zyme.parsePlan p.code p.roots).getD []

structure Valid (p : Zyme.Packet) : Prop where
  accept : Zyme.check p = some ()
  semantics : Zyme.Preserves p
  parsed : Zyme.parsePlan p.code p.roots = some (plan p)
  batch : ∀ i blocks tail, Lanes.batch (plan p) i blocks tail = retire (job p) i (inputs blocks tail) ∧
    Lanes.batch (plan p) i blocks tail = retire (Zyme.invoke p) i (inputs blocks tail)

theorem valid {p : Zyme.Packet} (ok : Zyme.check p = some ()) : Valid p := by
  have cert := Zyme.check_sound p ok
  have parsed : Zyme.parsePlan p.code p.roots = some (plan p) := by
    obtain ⟨_,_,_,_,_,hp,_⟩ := cert
    simp [plan,hp]
  exact ⟨ok,cert,parsed,compiled ok parsed⟩

structure Sample where
  groups : List Rows
  tail : Rows
  old : Row
  actual : Row
  err : Option Nat

def Sample.args (s : Sample) := s.groups.flatten ++ s.tail

def answer (s : Sample) (t : Trace Values) :=
  t.fault = s.err ∧ writeBack words t s.old = s.actual

instance (s : Sample) (t : Trace Values) : Decidable (answer s t) := by unfold answer; infer_instance

def matchesSample (p : Zyme.Packet) (s : Sample) :=
  decide ((∀ xs ∈ s.groups, xs.length = 64) ∧ s.tail.length < 64 ∧
    (∀ x ∈ s.args, x.length = p.arity) ∧ s.old.length = s.args.length * roots (plan p) ∧
    answer s (retire (dag (plan p)) 0 (s.args.map lookup)))

def confirmed (p : Zyme.Packet) (s : Sample) :=
  answer s (batch (plan p) 0 (s.groups.map load) (s.tail.map lookup)) ∧
  answer s (retire (job p) 0 (s.args.map lookup)) ∧
  answer s (retire (Zyme.invoke p) 0 (s.args.map lookup))

theorem confirm {p : Zyme.Packet} {s : Sample} (ok : Valid p)
    (test : matchesSample p s = true) : confirmed p s := by
  obtain ⟨sizes,_,_,_,expected⟩ := of_decide_eq_true test
  obtain ⟨src,code⟩ := implemented ok.accept ok.parsed
  unfold confirmed
  rw [batch_eq,loaded_all sizes,src,code]
  exact ⟨expected,expected,expected⟩

theorem fault {p : Zyme.Packet} {s : Sample} {j : Nat} (test : confirmed p s)
    (err : s.err = some j) :
    ∃ pre x post ys, s.args.map lookup = pre ++ x::post ∧ pre.length = j ∧
      pre.mapM (Zyme.invoke p) = some ys ∧ Zyme.invoke p x = none ∧
      s.actual = writeBack words ⟨ys,some j⟩ s.old := by
  obtain ⟨failed,observed⟩ := test.2.2
  cases h : retire (Zyme.invoke p) 0 (s.args.map lookup) with
  | mk ys e =>
    rw [h,err] at failed
    change e = some j at failed
    subst e
    obtain ⟨pre,x,post,eq,good,bad,pos⟩ := retire_fault.mp h
    rw [h] at observed
    exact ⟨pre,x,post,ys,eq,by omega,good,bad,observed.symm⟩

def vector (m : Nat) (xs : Row) : Vec m := fun i => xs[i.val]?.getD 0

def arm (add : Bool) (xs ys out : Row) (pass : Bool) :=
  let x := vector 8 xs
  let y := vector 8 ys
  decide (xs.length = 64 ∧ ys.length = 64 ∧
    out = rows (fun i => wrapped add (x i) (y i)) ∧
    pass = decide (total add x y = 0))

theorem arm_ok {add pass : Bool} {xs ys out : Row} (h : arm add xs ys out pass = true) :
    (pass = true ↔ ∀ i, Zyme.compute (kind add) (vector 8 xs i) (vector 8 ys i) =
       some (vector 8 out i)) ∧
    (pass = false ↔ ∃ i, Zyme.compute (kind add) (vector 8 xs i) (vector 8 ys i) = none) := by
  obtain ⟨_,_,rfl,rfl⟩ := of_decide_eq_true h
  let x := vector 8 xs
  let y := vector 8 ys
  let v := fun i => wrapped add (x i) (y i)
  have same : vector 8 (rows v) = v := by
    funext i
    have lt : i.val < (rows v).length := by rw [rows_size]; exact i.isLt
    rw [vector,List.getElem?_eq_getElem lt]
    simp [rows]
  change (decide (total add x y = 0) = true ↔
    ∀ i, Zyme.compute (kind add) (x i) (y i) = some (vector 8 (rows v) i)) ∧ _
  rw [same,← checked_iff]
  constructor
  · simp [checked,v]
  · simp only [decide_eq_false_iff_not,detected]

open Lean

def audit (names : List Name) : Elab.Command.CommandElabM Unit := do
  for n in names do
    unless (← getEnv).find? n |>.any (·.isTheorem) do throwError "{n}"
    for ax in ← Lean.collectAxioms n do
      unless [``propext,``Classical.choice,``Quot.sound].contains ax do throwError "{n} {ax}"

end Lanes
