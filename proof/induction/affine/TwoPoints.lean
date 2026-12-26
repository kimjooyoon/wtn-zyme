import Classifier

namespace AffineDAG

open Lanes (Stream)
def probe (x : UInt64) : Zyme.Inputs := fun _ => x

def compareAt (a b : Stream) : Option UInt64 :=
  if a (probe 0) = b (probe 0) then
    if a (probe 1) = b (probe 1) then none else some 1
  else some 0

def Verdict (a b : Stream) : Option UInt64 → Prop
  | none => ∀ ρ, a ρ = b ρ
  | some x => (x = 0 ∨ x = 1) ∧ a (probe x) ≠ b (probe x) ∧
      ∀ ρ, ρ 0 < x → a ρ = b ρ

variable {f g : Form} {a b : Stream} {p q : Zyme.Packet}

theorem natural (x : UInt64) (f : Form) :
    (read x f).map UInt64.toNat = Layout.checked (f.eval x) := by
  unfold read Zyme.checked Layout.checked
  split <;> rfl

theorem agree (f g : Form) (ρ : Zyme.Inputs) :
    render f ρ = render g ρ ↔
    Layout.checked (f.eval (ρ 0)) = Layout.checked (g.eval (ρ 0)) := by
  rw [← natural,← natural]
  unfold render
  cases read (ρ 0) f <;> cases read (ρ 0) g <;> simp [UInt64.toNat_inj]

theorem complete (zero : render f (probe 0) = render g (probe 0))
    (one : render f (probe 1) = render g (probe 1)) (ρ : Zyme.Inputs) :
    render f ρ = render g ρ := by
  rw [agree] at zero one ⊢
  simp only [Form.eval,probe,UInt64.toNat_zero,UInt64.toNat_one,Nat.zero_mul,Nat.one_mul,
    Nat.zero_add] at zero one
  exact Layout.determined _ _ _ _ zero one (ρ 0).toNat

theorem decision (f g : Form) :
    Verdict (render f) (render g) (compareAt (render f) (render g)) := by
  unfold compareAt
  split
  · rename_i zero
    split
    · exact complete zero (by assumption)
    · refine ⟨Or.inr rfl,by assumption,?_⟩
      intro ρ lt
      rw [UInt64.lt_iff_toNat_lt,UInt64.toNat_one] at lt
      have h : ρ 0 = 0 := UInt64.toNat_inj.mp (show (ρ 0).toNat = 0 by omega)
      simpa [render,h,probe] using zero
  · refine ⟨Or.inl rfl,by assumption,?_⟩
    intro ρ lt
    rw [UInt64.lt_iff_toNat_lt,UInt64.toNat_zero] at lt
    omega

theorem equivalent (f g : Form) :
    compareAt (render f) (render g) = none ↔ ∀ ρ, render f ρ = render g ρ := by
  constructor
  · intro same
    have d := decision f g
    rw [same] at d
    exact d
  · intro same
    simp [compareAt,same]

theorem context (used : Zyme.used ns = true) (test : accepts ns = true) :
    ∃ f, Lanes.dag ns = render f := by
  obtain ⟨f,ok⟩ := (exact_classifier ns).mp test
  exact ⟨f,sound used ok⟩

theorem context_decision {ls rs : List Zyme.Node}
    (lu : Zyme.used ls = true) (ru : Zyme.used rs = true)
    (l : accepts ls = true) (r : accepts rs = true) :
    Verdict (Lanes.dag ls) (Lanes.dag rs) (compareAt (Lanes.dag ls) (Lanes.dag rs)) := by
  obtain ⟨f,lf⟩ := context lu l
  obtain ⟨g,rg⟩ := context ru r
  rw [lf,rg]
  exact decision f g

def observed (p q : Zyme.Packet) : Option UInt64 :=
  compareAt (Lanes.dag (Lanes.plan p)) (Lanes.dag (Lanes.plan q))

def Verified (p q : Zyme.Packet) (answer : Option UInt64) :=
  observed p q = answer ∧ Verdict (Zyme.invoke p) (Zyme.invoke q) answer ∧
    Verdict (Lanes.job p) (Lanes.job q) answer

theorem comparison {result : Option UInt64} (left : Certificate .compare p f)
    (right : Certificate .compare q g) (same : compareAt (render f) (render g) = result) :
    Verified p q result := by
  have proof := decision f g
  rw [same] at proof
  unfold Verified observed
  rw [left.dag,right.dag,left.compiled,right.compiled,left.source,right.source]
  exact ⟨same,proof,proof⟩

def unused : List Zyme.Node := [.slot 0,.bin .add 0 0,.root .num 0]
def identity : List Zyme.Node := [.slot 0,.root .num 0]
def square : List Zyme.Node := [.slot 0,.bin .mul 0 0,.root .num 1]
def annihilate : List Zyme.Node :=
  [.slot 0,.lit 1,.bin .add 0 1,.lit 0,.bin .mul 2 3,.root .num 4]
def allZero : List Zyme.Node := [.slot 0,.lit 0,.bin .mul 0 1,.root .num 2]
def top : UInt64 := 18446744073709551615

theorem rejects_dead :
    accepts unused = true ∧ classify .kernel unused = some input ∧ Zyme.used unused = false ∧
    compareAt (Lanes.dag unused) (Lanes.dag identity) = none ∧
    Lanes.dag unused (probe top) = none ∧ render input (probe top) = some [(.num,top)] := by
  decide +kernel

theorem rejects_square :
    accepts square = false ∧ classify .kernel square = none ∧ Zyme.used square = true ∧
    compareAt (Lanes.dag square) (Lanes.dag identity) = none ∧
    Lanes.dag square (probe 2) ≠ Lanes.dag identity (probe 2) := by
  decide +kernel

theorem rejects_zero :
    accepts annihilate = false ∧ classify .kernel annihilate = none ∧
    Zyme.used annihilate = true ∧ Zyme.used allZero = true ∧
    compareAt (Lanes.dag annihilate) (Lanes.dag allZero) = none ∧
    Lanes.dag annihilate (probe top) = none ∧ Lanes.dag allZero (probe top) = some [(.num,0)] := by
  decide +kernel

end AffineDAG
