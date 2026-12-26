import TwoPoints

namespace AffineDAG

open Lanes (Trace Values Vec)
open Zyme (Node)

def pair (f : Form) : UInt64 × UInt64 := (UInt64.ofNat f.slope,UInt64.ofNat f.bias)

def fused (f : Form) (x : UInt64) : Option UInt64 := do
  let y ← Zyme.compute .mul x (pair f).1
  Zyme.compute .add y (pair f).2

def pack (y : UInt64) : Values := [(.num,y)]
def scalar (f : Form) (x : UInt64) := (fused f x).map pack

variable {q : Zyme.Packet} {f : Form} {x : UInt64}

theorem coordinate (ok : Finite f) :
    (pair f).1.toNat = f.slope ∧ (pair f).2.toNat = f.bias := by
  simp only [pair,UInt64.toNat_ofNat']
  exact ⟨Nat.mod_eq_of_lt ok.1,Nat.mod_eq_of_lt ok.2⟩

theorem fusion (ok : Finite f) (x : UInt64) : fused f x = read x f := by
  simp only [fused,Zyme.compute,(coordinate ok).1,(coordinate ok).2,read,Form.eval,Option.bind_eq_bind]
  unfold Zyme.checked
  split
  · simp only [Option.bind_some,UInt64.toNat_ofNatLT]
  · rename_i gt
    rw [dite_eq_right (by omega)]
    rfl

theorem result (cert : Certificate .kernel q f) (x : UInt64) :
    scalar f x = Zyme.invoke q (probe x) := by
  rw [cert.compiled,scalar,fusion (cert.fits rfl)]
  rfl

def indexed (ρ : Zyme.Inputs) (i : Nat) (s : Zyme.State UInt64) :
    List Node → Except Nat (Zyme.State UInt64)
  | [] => .ok s
  | n::ns =>
    match Zyme.node (Zyme.strict ρ) s n with
    | none => .error i
    | some u => indexed ρ (i+1) u ns

def slow (q : Zyme.Packet) (x : UInt64) : Except Nat Values :=
  match indexed (probe x) 0 {} (Lanes.plan q) with
  | .error i => .error i
  | .ok s => .ok s.outputs.reverse

def apply (q : Zyme.Packet) (f : Form) (x : UInt64) : Except Nat Values :=
  match scalar f x with
  | some ys => .ok ys
  | none => slow q x

theorem forget (ρ : Zyme.Inputs) (ns : List Node) (i : Nat) (s : Zyme.State UInt64) :
    (indexed ρ i s ns).toOption = ns.foldlM (Zyme.node (Zyme.strict ρ)) s := by
  induction ns generalizing s i with
  | nil => rfl
  | cons n ns ih =>
    rw [indexed,List.foldlM_cons]
    cases Zyme.node (Zyme.strict ρ) s n with
    | none => rfl
    | some u => exact ih (i+1) u

theorem located {ρ : Zyme.Inputs} {s : Zyme.State UInt64} {ns : List Node} {i j : Nat}
    (bad : indexed ρ i s ns = .error j) :
    ∃ pre n post u, ns = pre ++ n::post ∧ i + pre.length = j ∧
      pre.foldlM (Zyme.node (Zyme.strict ρ)) s = some u ∧ Zyme.node (Zyme.strict ρ) u n = none := by
  induction ns generalizing s i with
  | nil => contradiction
  | cons n ns ih =>
    rw [indexed] at bad
    cases h : Zyme.node (Zyme.strict ρ) s n with
    | none =>
      rw [h] at bad
      cases bad
      exact ⟨[],n,ns,s,rfl,rfl,rfl,h⟩
    | some v =>
      rw [h] at bad
      obtain ⟨pre,k,post,u,eq,pos,pass,fail⟩ := ih bad
      exact ⟨n::pre,k,post,u,by simp [eq],by simp only [List.length_cons]; omega,
        by rw [List.foldlM_cons,h]; exact pass,fail⟩

theorem reference (q : Zyme.Packet) (x : UInt64) :
    (slow q x).toOption = Lanes.dag (Lanes.plan q) (probe x) := by
  unfold slow Lanes.dag Zyme.evalDag
  rw [← forget _ _ 0]
  cases indexed (probe x) 0 {} (Lanes.plan q) <;> rfl

theorem fallback (cert : Certificate .kernel q f) (x : UInt64) : apply q f x = slow q x := by
  have eq : scalar f x = (slow q x).toOption := by
    rw [reference,result cert,cert.dag,cert.compiled]
  unfold apply
  rw [eq]
  cases slow q x <;> rfl

theorem precise {j : Nat} (cert : Certificate .kernel q f) (fail : apply q f x = .error j) :
    Zyme.invoke q (probe x) = none ∧
    ∃ pre n post u, Lanes.plan q = pre ++ n::post ∧ pre.length = j ∧
      pre.foldlM (Zyme.node (Zyme.strict (probe x))) {} = some u ∧
      Zyme.node (Zyme.strict (probe x)) u n = none := by
  rw [fallback cert] at fail
  have eq := reference q x
  rw [fail,cert.dag,← cert.compiled] at eq
  refine ⟨eq.symm,?_⟩
  unfold slow at fail
  split at fail
  · rename_i bad
    cases fail
    simpa using located bad
  · contradiction

def offsets (f : Form) (xs : Vec 1) :=
  (Lanes.checked true xs (fun _ => (pair f).2)).map (fun ys j => pack (ys j))

def batch (f : Form) (parts : List (Vec 1)) (tail : List UInt64) : Trace Values :=
  if f.slope = 1 ∧ !parts.isEmpty then Lanes.schedule (scalar f) (offsets f) 0 parts tail
  else Lanes.retire (scalar f) 0 (Lanes.inputs parts tail)

theorem offset (ok : Finite f) (one : f.slope = 1) (x : UInt64) :
    scalar f x = (Zyme.compute .add x (pair f).2).map pack := by
  rw [scalar,fusion ok]
  simp only [read,Form.eval,one,Nat.mul_one,Zyme.compute,(coordinate ok).2]

theorem scheduled (ok : Finite f) (parts : List (Vec 1)) (tail : List UInt64) :
    batch f parts tail = Lanes.retire (scalar f) 0 (Lanes.inputs parts tail) := by
  unfold batch
  split
  · rename_i fast
    apply Lanes.schedule_eq
    intro xs ys eq i
    obtain ⟨zs,test,rfl⟩ := Option.map_eq_some_iff.mp eq
    have pass := Lanes.checked_iff.mp test i
    rw [offset ok fast.1]
    exact congrArg (Option.map pack) pass
  · rfl

theorem batched (cert : Certificate .kernel q f) (parts : List (Vec 1)) (tail : List UInt64) :
    batch f parts tail =
      Lanes.retire (fun x => Zyme.invoke q (probe x)) 0 (Lanes.inputs parts tail) ∧
    batch f parts tail =
      Lanes.retire (fun x => Lanes.job q (probe x)) 0 (Lanes.inputs parts tail) := by
  simp only [scheduled (cert.fits rfl),funext (result cert),cert.compiled,cert.source,and_self]

theorem preservation {parts : List (Vec 1)} {tail old : List UInt64}
    {ys : List Values} {j : Nat} (cert : Certificate .kernel q f)
    (bad : batch f parts tail = ⟨ys,some j⟩) :
    (ys.flatMap Lanes.words).length = j ∧
    (Lanes.writeBack Lanes.words (batch f parts tail) old).drop j = old.drop j ∧
    ∃ before x after, Lanes.inputs parts tail = before ++ x::after ∧ before.length = j ∧
      before.mapM (fun a => Zyme.invoke q (probe a)) = some ys ∧ Zyme.invoke q (probe x) = none := by
  have fixed : ∀ a y, Zyme.invoke q (probe a) = some y → (Lanes.words y).length = 1 := by
    intro a y h
    rw [← result cert,scalar] at h
    obtain ⟨_,_,rfl⟩ := Option.map_eq_some_iff.mp h
    rfl
  rw [(batched cert _ _).1] at bad ⊢
  obtain ⟨len,untouched⟩ := Lanes.untouched (pack := Lanes.words) fixed bad old
  obtain ⟨pre,a,post,rfl',pass,err,pos⟩ := Lanes.retire_fault.mp bad
  simp only [Nat.sub_zero,Nat.mul_one] at len untouched
  exact ⟨len,untouched,pre,a,post,rfl',by omega,pass,err⟩

end AffineDAG
