import Consumed

namespace AffineDAG

open Zyme (Node Op)

def report {α : Type} (s : Zyme.State α) : Option α :=
  match s.outputs with
  | [(.num,v)] => some v
  | _ => none

def classify (mode : Mode) (ns : List Node) : Option Form := do
  guard (Zyme.arity ns = 1)
  guard (mode = .compare ∨ 2 ≤ ns.foldl Zyme.next 0)
  report (← ns.foldlM (Zyme.node (algebra mode)) {})

def render (f : Form) (ρ : Zyme.Inputs) : Zyme.Result :=
  (read (ρ 0) f).map fun y => [(.num,y)]

variable {mode : Mode} {ns : List Node} {f g : Form} {q : Zyme.Packet}

theorem reported {α : Type} {s : Zyme.State α} {v : α} :
    report s = some v ↔ s.outputs = [(.num,v)] := by
  unfold report
  split <;> simp_all

theorem classified :
    classify mode ns = some f ↔ Zyme.arity ns = 1 ∧
    (mode = .compare ∨ 2 ≤ ns.foldl Zyme.next 0) ∧
    ∃ s, ns.foldlM (Zyme.node (algebra mode)) {} = some s ∧ s.outputs = [(.num,f)] := by
  simp only [classify,guard,Option.bind_eq_bind,Option.bind_eq_some_iff,reported]
  by_cases ar : Zyme.arity ns = 1 <;>
    by_cases pass : mode = .compare ∨ 2 ≤ ns.foldl Zyme.next 0 <;>
      simp only [ar,pass,ite_true,ite_false,true_and,false_and] <;> simp_all

theorem sound (used : Zyme.used ns = true) (ok : classify mode ns = some f) :
    Lanes.dag ns = render f := by
  obtain ⟨one,_,_,pass,out⟩ := classified.mp ok
  exact funext (numeric pass used one out)

theorem bounded (ok : classify .kernel ns = some f) : Finite f := by
  obtain ⟨_,_,s,pass,out⟩ := classified.mp ok
  apply (known 0 pass (by simp [Known]) (.num,f) (by simp [out])).1 rfl

theorem live (ok : Zyme.check q = some ()) : Zyme.used (Lanes.plan q) = true := by
  obtain ⟨_,_,_,_,_,parsed,_,used,_⟩ := Zyme.check_sound q ok
  simpa [Lanes.plan,parsed] using used

structure Certificate (mode : Mode) (q : Zyme.Packet) (f : Form) : Prop where
  accepts : Zyme.check q = some ()
  extraction : classify mode (Lanes.plan q) = some f
  source : Lanes.job q = render f
  compiled : Zyme.invoke q = render f
  dag : Lanes.dag (Lanes.plan q) = render f
  fits : mode = .kernel → Finite f

theorem certify (ok : Zyme.check q = some ()) (got : classify mode (Lanes.plan q) = some f) :
    Certificate mode q f := by
  have r := sound (live ok) got
  obtain ⟨a,b⟩ := Lanes.implemented ok (Lanes.valid ok).parsed
  exact ⟨ok,got,a.trans r,b.trans r,r,fun m => bounded (m ▸ got)⟩

abbrev Token := Option UInt64

def literalOf (f : Form) : Token :=
  if f.literal ∧ f.slope = 0 then Zyme.checked f.bias else none

def positive (t : Token) : Bool := t.any fun n => decide (0 < n.toNat)

def structural : Op → Token → Token → Option Token
  | .add, _, _ => some none
  | .mul, l, r => if positive r || positive l then some none else none
  | _, _, _ => none

def skeleton : Zyme.Algebra Token := ⟨some,fun _ => none,structural⟩

def accepts (ns : List Node) : Bool :=
  decide (Zyme.arity ns = 1) && ((ns.foldlM (Zyme.node skeleton) {}).bind report).isSome

def eraseReg (p : Reg) : Zyme.Ty × Token := (p.1,literalOf p.2)

def erase (s : Sheet) : Zyme.State Token :=
  ⟨s.regs.map eraseReg,s.outputs.map eraseReg,s.checks.map literalOf⟩

theorem is_factor (f : Form) : positive (literalOf f) = factor .compare f := by
  unfold positive literalOf factor Zyme.checked
  split
  · rename_i ok
    split <;> simp_all [UInt64.toNat_ofNatLT]
  · rename_i bad
    simp
    grind

theorem erase_op (op : Op) (f g : Form) :
    structural op (literalOf f) (literalOf g) =
      (combine .compare op f g).map literalOf := by
  cases op <;> try rfl
  simp only [structural,is_factor]
  cases r : factor .compare g <;> cases l : factor .compare f <;>
    simp [combine,guard,raw,r,l,scale,literalOf]

theorem erase_output (s : Sheet) (t : Zyme.Ty) (a : Reg) :
    Zyme.output (erase s) t (eraseReg a) = (Zyme.output s t a).map erase := by
  unfold Zyme.output
  by_cases h : a.1 = t <;> simp [eraseReg,erase,h]

theorem erase_binary (s : Sheet) (op : Op) (a b : Reg) :
    Zyme.binary skeleton (erase s) op (eraseReg a) (eraseReg b) =
      (Zyme.binary (algebra .compare) s op a b).map erase := by
  by_cases h : (a.1,b.1) = op.inputs
  · simp only [Zyme.binary,eraseReg,h,ite_true,skeleton,algebra,erase_op]
    cases combine .compare op a.2 b.2 <;> rfl
  · simp [Zyme.binary,eraseReg,h]

theorem erase_node (s : Sheet) (n : Node) :
    Zyme.node skeleton (erase s) n =
      (Zyme.node (algebra .compare) s n).map erase := by
  have get (i : Nat) : (erase s).regs.reverse[i]? = s.regs.reverse[i]?.map eraseReg := by
    simp only [erase,← List.map_reverse,List.getElem?_map]
  cases n with
  | lit k =>
    simp [Zyme.node,skeleton,algebra,Zyme.push,erase,eraseReg,literalOf,constant,word]
  | slot => rfl
  | bin op i j =>
    rw [Zyme.node,Zyme.node,get,get]
    cases s.regs.reverse[i]? <;> cases s.regs.reverse[j]? <;>
      simp [erase_binary]
  | root ty i =>
    rw [Zyme.node,Zyme.node,get]
    cases s.regs.reverse[i]? <;> simp [erase_output]

theorem erase_run (ns : List Node) (s : Sheet) :
    ns.foldlM (Zyme.node skeleton) (erase s) =
      (ns.foldlM (Zyme.node (algebra .compare)) s).map erase := by
  induction ns generalizing s with
  | nil => rfl
  | cons n ns ih =>
    rw [List.foldlM_cons,List.foldlM_cons,erase_node]
    cases Zyme.node (algebra .compare) s n with
    | none => rfl
    | some u => exact ih u

theorem erase_report (s : Sheet) : report (erase s) = (report s).map literalOf := by
  unfold report erase
  cases s.outputs with
  | nil => rfl
  | cons p ps =>
    obtain ⟨t,a⟩ := p
    cases ps <;> cases t <;> rfl

theorem exact_classifier (ns : List Node) :
    accepts ns = true ↔ ∃ f, classify .compare ns = some f := by
  have eq : ns.foldlM (Zyme.node skeleton) {} =
      (ns.foldlM (Zyme.node (algebra .compare)) {}).map erase := erase_run ns {}
  unfold accepts classify
  rw [eq]
  cases ns.foldlM (Zyme.node (algebra .compare)) {} with
  | none => simp [guard]
  | some s =>
    by_cases one : Zyme.arity ns = 1 <;>
      simp [one,guard,erase_report,Option.isSome_iff_exists,show (failure : Option Unit) = none from rfl]

end AffineDAG
