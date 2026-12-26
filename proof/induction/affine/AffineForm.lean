import LaneProof

namespace AffineDAG

open Zyme (Op Node)

inductive Mode where
  | kernel | compare
  deriving DecidableEq

structure Form where
  slope : Nat
  bias : Nat
  literal : Bool := false
  deriving DecidableEq

def constant (n : UInt64) : Form := ⟨0,n.toNat,true⟩
def input : Form := ⟨1,0,false⟩

def Form.eval (f : Form) (x : UInt64) := x.toNat * f.slope + f.bias
def Safe (x : UInt64) (f : Form) := f.eval x < UInt64.size
def read (x : UInt64) (f : Form) := Zyme.checked (f.eval x)
def Finite (f : Form) := f.slope < UInt64.size ∧ f.bias < UInt64.size

instance (f : Form) : Decidable (Finite f) := by unfold Finite; infer_instance

def factor (mode : Mode) (f : Form) :=
  decide (f.slope = 0 ∧ 0 < f.bias ∧ f.bias < UInt64.size ∧ (mode = .kernel ∨ f.literal = true))

def plus (f g : Form) : Form := ⟨f.slope + g.slope,f.bias + g.bias,false⟩
def scale (f : Form) (k : Nat) : Form := ⟨f.slope * k,f.bias * k,false⟩

def raw (mode : Mode) : Op → Form → Form → Option Form
  | .add, f, g => some (plus f g)
  | .mul, f, g =>
    if factor mode g then some (scale f g.bias)
    else if factor mode f then some (scale g f.bias)
    else none
  | _, _, _ => none

def combine (mode : Mode) (op : Op) (f g : Form) : Option Form := do
  let h ← raw mode op f g
  guard (mode = .compare ∨ Finite h)
  return h

def algebra (mode : Mode) : Zyme.Algebra Form :=
  ⟨constant,fun _ => input,combine mode⟩

variable {mode : Mode} {op : Op} {f g h : Form} {x : UInt64}

theorem word (x : UInt64) : Zyme.checked x.toNat = some x := by
  rw [Zyme.checked,dite_eq_left x.toNat_lt_size]
  exact congrArg some (UInt64.toNat_inj.mp (by rw [UInt64.toNat_ofNatLT]))

theorem readable : (read x f).isSome = true ↔ Safe x f := by
  unfold read Zyme.checked Safe
  split <;> simp_all

theorem literal (x v : UInt64) : read x (constant v) = some v := by
  simp [read,Form.eval,constant,word]

theorem argument (x : UInt64) : read x input = some x := by
  simp [read,Form.eval,input,word]

theorem sum (x : UInt64) (f g : Form) :
    (plus f g).eval x = f.eval x + g.eval x := by
  simp only [Form.eval,plus,Nat.mul_add]
  omega

theorem scaled (x : UInt64) (f : Form) (ok : factor mode g = true) :
    (scale f g.bias).eval x = f.eval x * g.eval x ∧
    (Safe x (scale f g.bias) → Safe x f ∧ Safe x g) := by
  obtain ⟨zero,pos,small,_⟩ := of_decide_eq_true ok
  have right : g.eval x = g.bias := by simp [Form.eval,zero]
  have eq : (scale f g.bias).eval x = f.eval x * g.eval x := by
    rw [right]
    simp [Form.eval,scale,Nat.add_mul,Nat.mul_assoc]
  refine ⟨eq,?_⟩
  unfold Safe
  rw [eq,right]
  exact fun pass => ⟨Nat.lt_of_le_of_lt (Nat.le_mul_of_pos_right _ pos) pass,small⟩

theorem combine_ok (ok : combine mode op f g = some h) :
    raw mode op f g = some h ∧ (mode = .kernel → Finite h) := by
  simp [combine,guard,Option.bind_eq_some_iff] at ok
  obtain ⟨r,pass⟩ := ok
  refine ⟨r,fun m => ?_⟩
  simp [m] at pass
  exact pass

theorem operation (ok : combine mode op f g = some h) (x : UInt64) :
    (Safe x h → Safe x f ∧ Safe x g) ∧
    (∀ a b : UInt64, a.toNat = f.eval x → b.toNat = g.eval x →
      Zyme.compute op a b = read x h) := by
  have r := (combine_ok ok).1
  cases op <;> try contradiction
  · cases r
    simp only [Safe,read,Zyme.compute,sum]
    exact ⟨fun _ => by omega,fun _ _ l t => by rw [l,t]⟩
  · simp only [raw] at r
    split at r
    · rename_i pass
      cases r
      obtain ⟨val,imp⟩ := scaled x f pass
      exact ⟨imp,fun a b l t => by simp only [Zyme.compute,read,val,l,t]⟩
    · split at r
      · rename_i pass
        cases r
        obtain ⟨val,imp⟩ := scaled x g pass
        exact ⟨fun good => (imp good).symm,fun a b l t => by
          simp only [Zyme.compute,read,val,l,t,Nat.mul_comm]⟩
      · contradiction

theorem interpret (ok : combine mode op f g = some h) (x : UInt64) :
    Zyme.applyOp op (read x f) (read x g) = read x h := by
  obtain ⟨deps,compute⟩ := operation ok x
  by_cases a : Safe x f
  · by_cases b : Safe x g
    · unfold Zyme.applyOp
      rw [show read x f = some (UInt64.ofNatLT _ a) from dite_eq_left a,
          show read x g = some (UInt64.ofNatLT _ b) from dite_eq_left b]
      exact compute _ _ UInt64.toNat_ofNatLT UInt64.toNat_ofNatLT
    · have bad : ¬ Safe x h := fun p => b (deps p).2
      simp [Zyme.applyOp,read,Zyme.checked,show ¬ g.eval x < UInt64.size from b,
        show ¬ h.eval x < UInt64.size from bad]
  · have bad : ¬ Safe x h := fun p => a (deps p).1
    simp [Zyme.applyOp,read,Zyme.checked,show ¬ f.eval x < UInt64.size from a,
      show ¬ h.eval x < UInt64.size from bad]

end AffineDAG
