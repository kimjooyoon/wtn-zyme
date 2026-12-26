import AffineAudit

namespace AffineDAG

open Lanes (Vec Trace Values)
abbrev Receipt := Nat × Nat
def receipt : Except Nat Values → Receipt
  | .ok [(.num,v)] => (0,v.toNat)
  | .error j => (7,j)
  | _ => (25,0)

def tagged (q : Zyme.Packet) (f : Form) (args : List UInt64) :=
  args.map fun x => receipt (apply q f x)

def direct (q : Zyme.Packet) (args : List UInt64) :=
  args.map fun x => receipt (slow q x)

variable {q : Zyme.Packet} {f : Form}

theorem scalar_rows {xs : List UInt64} {got : List Receipt} (cert : Certificate .kernel q f)
    (seen : tagged q f xs = got) : direct q xs = got := by
  simpa only [tagged,direct,fallback cert] using seen

structure Trial where
  groups : List (List UInt64)
  tail : List UInt64
  old : List UInt64
  actual : List UInt64
  fault : Option Nat

def Trial.args (t : Trial) := t.groups.flatten ++ t.tail
def Trial.parts (t : Trial) := t.groups.map (Lanes.vector 1)

theorem assembled {groups : List (List UInt64)} (ok : ∀ g ∈ groups, g.length = 8) :
    (groups.map (Lanes.vector 1)).flatMap Lanes.rows = groups.flatten := by
  induction groups with
  | nil => rfl
  | cons g groups ih =>
    obtain ⟨size,rest⟩ := List.forall_mem_cons.mp ok
    have head : Lanes.rows (Lanes.vector 1 g) = g := by
      apply List.ext_getElem
      · rw [Lanes.rows_size,size]
      intro i _ hi
      simp [Lanes.rows,Lanes.vector,List.getElem?_eq_getElem hi]
    rw [List.map_cons,List.flatMap_cons,List.flatten_cons,head,ih rest]

def answer (t : Trial) (tr : Trace Values) :=
  tr.fault = t.fault ∧ Lanes.writeBack Lanes.words tr t.old = t.actual

instance (t : Trial) (tr : Trace Values) : Decidable (answer t tr) := by
  unfold answer
  infer_instance

def replay (f : Form) (t : Trial) :=
  decide ((∀ g ∈ t.groups, g.length = 8) ∧ t.tail.length < 8 ∧ t.old.length = t.args.length ∧
    answer t (Lanes.retire (scalar f) 0 t.args))

def Recorded (q : Zyme.Packet) (f : Form) (t : Trial) :=
  answer t (batch f t.parts t.tail) ∧
  answer t (Lanes.retire (fun x => Zyme.invoke q (probe x)) 0 t.args) ∧
  answer t (Lanes.retire (fun x => Lanes.job q (probe x)) 0 t.args)

theorem record {t : Trial} (cert : Certificate .kernel q f) (ok : replay f t = true) :
    Recorded q f t := by
  obtain ⟨size,_,_,seen⟩ := of_decide_eq_true ok
  have loaded : Lanes.inputs t.parts t.tail = t.args := by
    rw [Trial.parts,Lanes.inputs,assembled size]; rfl
  have yes : answer t (batch f t.parts t.tail) := by
    rw [scheduled (cert.fits rfl),loaded]
    exact seen
  obtain ⟨compiled,source⟩ := batched cert t.parts t.tail
  rw [loaded] at compiled source
  exact ⟨yes,compiled ▸ yes,source ▸ yes⟩

theorem difference {p q : Zyme.Packet} {x : UInt64}
    (left : Zyme.check p = some ()) (right : Zyme.check q = some ())
    (same : observed p q = none)
    (bad : Lanes.dag (Lanes.plan p) (probe x) ≠ Lanes.dag (Lanes.plan q) (probe x)) :
    compareAt (Zyme.invoke p) (Zyme.invoke q) = none ∧
    Zyme.invoke p (probe x) ≠ Zyme.invoke q (probe x) ∧
    Lanes.job p (probe x) ≠ Lanes.job q (probe x) := by
  obtain ⟨lp,cp⟩ := Lanes.implemented left (Lanes.valid left).parsed
  obtain ⟨lq,cq⟩ := Lanes.implemented right (Lanes.valid right).parsed
  rw [lp,lq,cp,cq]
  exact ⟨same,bad,bad⟩

run_cmd Lanes.audit [``scalar_rows,``assembled,``record,``difference]

end AffineDAG
