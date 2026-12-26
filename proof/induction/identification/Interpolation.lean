import Verified
import Fused

namespace Identification

open Refine (Answer Example Tests Model Fits Agrees)
open AffineDAG (Form)

def canonical (f : Form) : Form := ⟨f.slope,f.bias,false⟩

def predictor (f : Form) : Model :=
  ⟨1,.num,fun args => (AffineDAG.read (Refine.inputs args 0) f).map Answer.num⟩

def anchors : Tests → Option (Example × Example)
  | [] => none
  | a::xs => (xs.find? (fun b => decide (a.args ≠ b.args))).map (a,·)

def Diverse (h : Tests) : Prop := (anchors h).isSome = true

instance (h : Tests) : Decidable (Diverse h) := by unfold Diverse; infer_instance

def interpolate (x y z w : Nat) : Form :=
  let slope := (w - y) / (z - x)
  ⟨slope,y - x*slope,false⟩

def line : Example → Example → Option Form
  | ⟨[x],.num y⟩,⟨[z],.num w⟩ =>
    if x.toNat < z.toNat then some (interpolate x.toNat y.toNat z.toNat w.toNat)
    else if z.toNat < x.toNat then some (interpolate z.toNat w.toNat x.toNat y.toNat)
    else none
  | _,_ => none

def solve (h : Tests) : Option Form := do
  let (a,b) ← anchors h
  let f ← line a b
  guard (h.all fun e => decide (Fits (predictor f) e))
  return f

variable {a b : Example} {f g : Form} {h : Tests} {x z : UInt64}

theorem selected (found : anchors h = some (a,b)) : a ∈ h ∧ b ∈ h ∧ a.args ≠ b.args := by
  cases h with
  | nil => contradiction
  | cons e xs =>
    obtain ⟨v,mem,eq⟩ := Option.map_eq_some_iff.mp found
    cases eq
    have different := List.find?_some mem
    exact ⟨List.mem_cons_self,List.mem_cons_of_mem _ (List.mem_of_find?_eq_some mem),
      of_decide_eq_true different⟩

theorem diverse_iff : Diverse h ↔ ∃ a ∈ h, ∃ b ∈ h, a.args ≠ b.args := by
  constructor
  · intro rich
    obtain ⟨⟨a,b⟩,found⟩ := Option.isSome_iff_exists.mp rich
    obtain ⟨ha,hb,diff⟩ := selected found
    exact ⟨a,ha,b,hb,diff⟩
  · rintro ⟨a,ha,b,hb,diff⟩
    cases h with
    | nil => contradiction
    | cons e xs =>
      cases find : xs.find? (fun y => decide (e.args ≠ y.args)) with
      | some => rw [Diverse,anchors,find]; rfl
      | none =>
        have same : ∀ v ∈ e::xs, e.args = v.args := by
          simp only [List.forall_mem_cons,true_and]
          simpa using List.find?_eq_none.mp find
        exact False.elim (diff ((same a ha).symm.trans (same b hb)))

theorem normalized (f : Form) :
    predictor (canonical f) = predictor f ∧ AffineDAG.render (canonical f) = AffineDAG.render f :=
  ⟨rfl,rfl⟩

theorem successful (ok : Fits (predictor f) a) :
    ∃ x y : UInt64, a.args = [x] ∧ a.expected = .num y ∧ f.eval x = y.toNat := by
  obtain ⟨_,size,out⟩ := ok
  obtain ⟨x,hx⟩ := List.length_eq_one_iff.mp size
  rw [hx] at out
  change (Zyme.checked (f.eval x)).map Answer.num = some a.expected at out
  obtain ⟨y,pass,answer⟩ := Option.map_eq_some_iff.mp out
  refine ⟨x,y,hx,answer.symm,?_⟩
  unfold Zyme.checked at pass
  split at pass
  · cases pass
    exact UInt64.toNat_ofNatLT.symm
  · contradiction

theorem interpolate_eq (f : Form) (lt : x.toNat < z.toNat) :
    interpolate x.toNat (f.eval x) z.toNat (f.eval z) = canonical f := by
  have pos : 0 < z.toNat - x.toNat := by omega
  have rise : f.eval z - f.eval x = (z.toNat-x.toNat)*f.slope := by
    rw [Nat.sub_mul]
    unfold Form.eval
    omega
  unfold interpolate
  rw [rise,Nat.mul_div_cancel_left _ pos]
  simp [Form.eval,canonical]

theorem reconstruct (ha : Fits (predictor f) a) (hb : Fits (predictor f) b)
    (diff : a.args ≠ b.args) : line a b = some (canonical f) := by
  obtain ⟨x,y,hx,hy,vy⟩ := successful ha
  obtain ⟨z,w,hz,hw,vw⟩ := successful hb
  obtain ⟨_,_⟩ := a
  obtain ⟨_,_⟩ := b
  cases hx
  cases hy
  cases hz
  cases hw
  have ne : x.toNat ≠ z.toNat := fun h => diff (by rw [UInt64.toNat_inj.mp h])
  simp only [line,← vy,← vw]
  split
  · exact congrArg some (interpolate_eq f (by assumption))
  · rw [ite_eq_left (show z.toNat < x.toNat by omega),interpolate_eq f (by omega)]

theorem solution (ok : solve h = some f) : Agrees (predictor f) h := by
  simp [solve,guard,Option.bind_eq_some_iff,List.all_eq_true] at ok
  obtain ⟨_,_,_,_,enough⟩ := ok
  exact enough

theorem unique (rich : Diverse h) (fit : Agrees (predictor f) h) :
    solve h = some (canonical f) := by
  obtain ⟨⟨a,b⟩,found⟩ := Option.isSome_iff_exists.mp rich
  obtain ⟨ha,hb,diff⟩ := selected found
  have usable := reconstruct (fit a ha) (fit b hb) diff
  have all : (h.all fun e => decide (Fits (predictor (canonical f)) e)) = true := by
    simp only [List.all_eq_true,decide_eq_true_eq,(normalized f).1]
    exact fit
  simp only [solve,found,Option.bind_eq_bind,Option.bind_some,usable,all]
  rfl

theorem impossible (rich : Diverse h) :
    solve h = none ↔ ¬∃ f, Agrees (predictor f) h := by
  constructor
  · rintro none ⟨f,ok⟩
    rw [unique rich ok] at none
    contradiction
  · intro no
    cases result : solve h with
    | some f => exact False.elim (no ⟨f,solution result⟩)
    | none => rfl

theorem determined (rich : Diverse h) (left : Agrees (predictor f) h)
    (right : Agrees (predictor g) h) :
    canonical f = canonical g ∧ predictor f = predictor g ∧ AffineDAG.render f = AffineDAG.render g := by
  have same := Option.some.inj ((unique rich left).symm.trans (unique rich right))
  refine ⟨same,?_,?_⟩
  · rw [← (normalized f).1,← (normalized g).1,same]
  · rw [← (normalized f).2,← (normalized g).2,same]

end Identification
