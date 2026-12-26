import BankProof
import FirstPass

namespace Reuse

open Lanes (Env Vec)

def scalar (img : Image) (b : Bank UInt64) (ρ : Zyme.Inputs) :=
  run (Zyme.strict ρ) img b

def vector (img : Image) (b : Bank (Vec m)) (ρ : Env m) :=
  (run (Lanes.algebra ρ) img b).map fun ys i => ys.map (Lanes.lane i)

def batch (img : Image) (b : Bank UInt64) (wide : Bank (Vec 8)) :=
  Lanes.schedule (scalar img b) (vector img wide)

variable {ns : List Zyme.Node} {q : Zyme.Packet} {img : Image}

theorem scalar_eq (pass : Accepted ns) (b : Bank UInt64) :
    scalar (layout ns) b = Lanes.dag ns := by
  funext ρ
  exact equality pass (Zyme.strict ρ) b

theorem vector_eq (pass : Accepted ns) (b : Bank (Vec m)) :
    vector (layout ns) b = Lanes.evaluate ns := by
  funext ρ
  unfold vector
  rw [equality pass]
  simp [Lanes.evaluate,Option.map_map,Function.comp_def,Lanes.project,List.map_reverse]
  cases ns.foldlM (Zyme.node (Lanes.algebra ρ)) {} <;> rfl

theorem batch_eq (pass : Accepted ns) (b : Bank UInt64) (wide : Bank (Vec 8)) :
    batch (layout ns) b wide = Lanes.batch ns := by
  unfold batch
  rw [scalar_eq pass,vector_eq pass]
  rfl

structure Certificate (q : Zyme.Packet) (img : Image) : Prop where
  packet : Lanes.Valid q
  allocated : layout (Lanes.plan q) = img
  forward : twoPass (Lanes.plan q) = img
  u16 : img.count ≤ 65536
  safe : ∀ w ∈ img.code, Fits img.count w
  single : ∀ b, scalar img b = Lanes.job q ∧ scalar img b = Zyme.invoke q
  groups : ∀ b wide i blocks tail, batch img b wide i blocks tail =
      Lanes.retire (Lanes.job q) i (Lanes.inputs blocks tail) ∧
    batch img b wide i blocks tail =
      Lanes.retire (Zyme.invoke q) i (Lanes.inputs blocks tail)

theorem certify (pass : Zyme.check q = some ())
    (max : (Lanes.plan q).foldl Zyme.next 0 ≤ 65536)
    (same : layout (Lanes.plan q) = img) : Certificate q img := by
  subst img
  have cert := Lanes.valid pass
  have ok := accepted pass
  obtain ⟨u16,safe⟩ := addresses (prepared ok) max
  refine ⟨cert,rfl,allocation _,u16,safe,?_,?_⟩
  · intro b
    obtain ⟨source,bytes⟩ := Lanes.implemented pass cert.parsed
    rw [scalar_eq ok,source,bytes]
    exact ⟨rfl,rfl⟩
  · intro b wide i blocks tail
    rw [batch_eq ok]
    exact cert.batch _ _ _

theorem observe (cert : Certificate q img) {s : Lanes.Sample}
    (test : Lanes.matchesSample q s = true) (b : Bank UInt64) (wide : Bank (Vec 8)) :
    Lanes.answer s (batch img b wide 0 (s.groups.map Lanes.load) (s.tail.map Lanes.lookup)) := by
  rw [← cert.allocated,batch_eq (accepted cert.packet.accept)]
  exact (Lanes.confirm cert.packet test).1

def bad (img : Image) (xs : List UInt64) :=
  (scalar img (fun _ => 0) (Lanes.lookup xs)).map Lanes.words

theorem distinguish (cert : Certificate q img) {mutant : Image} {xs ys : List UInt64}
    (witness : bad img xs = some ys)
    (wrong : bad mutant xs ≠ some ys) :
    mutant ≠ layout (Lanes.plan q) ∧
    scalar mutant (fun _ => 0) (Lanes.lookup xs) ≠ Zyme.invoke q (Lanes.lookup xs) := by
  constructor
  · intro e
    rw [e,cert.allocated] at wrong
    exact wrong witness
  · intro eq
    apply wrong
    unfold bad
    rw [eq,← (cert.single (fun _ => 0)).2]
    exact witness

end Reuse
