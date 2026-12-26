import Eligibility

namespace Identification

open Refine (Tests Agrees)
open AffineDAG (Form Certificate)

structure Candidate where
  packet : Zyme.Packet
  history : Tests
  validated : Refine.certify packet history = true

def Candidate.stage (c : Candidate) := Refine.stage c.packet c.history
def Candidate.positive (c : Candidate) := AffineDAG.accepts (Lanes.plan c.packet)
def Candidate.count (c : Candidate) := (Lanes.plan c.packet).foldl Zyme.next 0

structure Represents (c : Candidate) (f : Form) : Prop where
  graph : Certificate .compare c.packet f
  model : c.stage.model = predictor f

variable {c d : Candidate} {h : Tests} {f g : Form}

theorem checked (c : Candidate) : Zyme.check c.packet = some () := by
  have ok := c.validated
  simp only [Refine.certify,Bool.and_eq_true,decide_eq_true_eq] at ok
  exact ok.1.1.1

theorem trained (c : Candidate) : Refine.Ready c.stage :=
  (Refine.verified c.validated).ready

theorem recorded (r : Represents c f) : Agrees (predictor f) c.history := by
  rw [← r.model]
  exact (trained c).2.2.2.2

theorem displayed (c : Candidate) (cert : Certificate .compare c.packet f) :
    c.stage.model = predictor f := by
  have v := Refine.verified c.validated
  have width : c.packet.arity = 1 := by
    obtain ⟨_,_,_,_,_,parsed,_,_,_,arity,_⟩ := v.packet
    have one := (AffineDAG.classified.mp cert.extraction).1
    simpa [Lanes.plan,parsed,arity] using one
  have meaning : Zyme.meaning c.packet = AffineDAG.render f := v.code.symm.trans cert.compiled
  have vals (args : List UInt64) :
      c.stage.model.eval args = (AffineDAG.read (Refine.inputs args 0) f).map Refine.Answer.num := by
    change Refine.answer (Zyme.meaning c.packet (Refine.inputs args)) = _
    rw [meaning,AffineDAG.render]
    cases AffineDAG.read (Refine.inputs args 0) f <;> rfl
  have one : c.history ≠ [] := by
    have lo : 2 ≤ c.history.length := (trained c).1
    intro empty
    rw [empty] at lo
    contradiction
  obtain ⟨a,mem⟩ := List.exists_mem_of_ne_nil _ one
  have ok := (trained c).2.2.2.2 a mem
  have obs := ok.2.2
  rw [vals] at obs
  obtain ⟨_,_,eq⟩ := Option.map_eq_some_iff.mp obs
  have ty : c.stage.model.ty = .num := ok.1.symm.trans (by rw [← eq]; rfl)
  change Refine.Model.mk c.packet.arity c.stage.model.ty c.stage.model.eval = _
  rw [width,ty,funext vals]
  rfl

theorem represent (pos : c.positive = true) : ∃ f, Represents c f := by
  obtain ⟨f,pass⟩ := (AffineDAG.exact_classifier _).mp pos
  have cert := AffineDAG.certify (checked c) pass
  exact ⟨f,cert,displayed c cert⟩

theorem eligible (r : Represents c f) (rich : Diverse c.history) (size : 2 ≤ c.count) :
    Certificate .kernel c.packet f :=
  AffineDAG.certify (checked c)
    ((fast_iff (AffineDAG.live (checked c)) r.graph.extraction rich (recorded r)).mpr size)

theorem recognized (r : Represents c f) (rich : Diverse c.history) :
    solve c.history = some (canonical f) ∧ AffineDAG.Finite f ∧
    (AffineDAG.classify .kernel (Lanes.plan c.packet) = some f ↔ 2 ≤ c.count) := by
  have fit := recorded r
  obtain ⟨_,pos,ok⟩ := nonzero rich fit
  exact ⟨unique rich fit,finite_at ok pos,
    fast_iff (AffineDAG.live (checked c)) r.graph.extraction rich fit⟩

structure Equivalent (c d : Candidate) : Prop where
  models : c.stage.model = d.stage.model
  jobs : Refine.job c.packet = Refine.job d.packet
  graphs : Zyme.meaning c.packet = Zyme.meaning d.packet
  compiled : Zyme.invoke c.packet = Zyme.invoke d.packet
  compared : AffineDAG.Verified c.packet d.packet none
  checks : ∀ history tests, Refine.check c.stage.model history tests =
    Refine.check d.stage.model history tests
  batches : ∀ i groups tail, Lanes.batch (Lanes.plan c.packet) i groups tail =
    Lanes.batch (Lanes.plan d.packet) i groups tail

theorem identical (left : Represents c f) (right : Represents d g)
    (rich : Diverse h) (l : Agrees c.stage.model h) (r : Agrees d.stage.model h) :
    Equivalent c d := by
  rw [left.model] at l
  rw [right.model] at r
  obtain ⟨_,models,same⟩ := determined rich l r
  have model : c.stage.model = d.stage.model := left.model.trans (models.trans right.model.symm)
  have compiled := left.graph.compiled.trans (same.trans right.graph.compiled.symm)
  have v := Refine.verified c.validated
  have w := Refine.verified d.validated
  have meaning := v.code.symm.trans (compiled.trans w.code)
  have conclusion := (AffineDAG.equivalent f g).mpr (fun ρ => congrFun same ρ)
  refine ⟨model,v.source.trans (meaning.trans w.source.symm),meaning,compiled,
    AffineDAG.comparison left.graph right.graph conclusion,fun _ _ => by rw [model],?_⟩
  intro i groups tail
  rw [((Lanes.valid (checked c)).batch i groups tail).2,
    ((Lanes.valid (checked d)).batch i groups tail).2,compiled]

theorem held_out (lc : c.positive = true) (rd : d.positive = true)
    (rich : Diverse h) (l : Agrees c.stage.model h) (r : Agrees d.stage.model h) :
    Equivalent c d := by
  obtain ⟨_,left⟩ := represent lc
  obtain ⟨_,right⟩ := represent rd
  exact identical left right rich l r

theorem substitutable (lc : c.positive = true) (rd : d.positive = true)
    (rich : Diverse c.history) (history : c.history = d.history) :
    Equivalent c d ∧ ∀ xs, Refine.review c.stage xs = Refine.review d.stage xs := by
  have right : Agrees d.stage.model c.history := by
    rw [history]
    exact (trained d).2.2.2.2
  have eq := held_out lc rd rich (trained c).2.2.2.2 right
  refine ⟨eq,?_⟩
  intro xs
  change Refine.check c.stage.model c.history xs = Refine.check d.stage.model d.history xs
  rw [eq.models,history]

end Identification
