import Interpolation

namespace Identification

open AffineDAG (Form Safe Finite Sheet Mode factor combine raw scale algebra)
open Refine (Agrees)

variable {f g z : Form} {op : Zyme.Op} {n : Zyme.Node} {ns : List Zyme.Node}
  {s u v : Sheet} {x : UInt64} {h : Refine.Tests}

theorem finite_at (ok : Safe x f) (pos : 0 < x.toNat) : Finite f := by
  have le : f.slope ≤ x.toNat * f.slope := Nat.le_mul_of_pos_left _ pos
  unfold Safe Form.eval at ok
  unfold Finite
  omega

theorem nonzero (rich : Diverse h) (fit : Agrees (predictor f) h) :
    ∃ x, 0 < x.toNat ∧ Safe x f := by
  obtain ⟨a,ha,b,hb,ne⟩ := diverse_iff.mp rich
  obtain ⟨x,y,hx,_,ey⟩ := successful (fit a ha)
  obtain ⟨z,w,hz,_,ew⟩ := successful (fit b hb)
  have diff : x.toNat ≠ z.toNat := fun h => ne (by rw [hx,hz,UInt64.toNat_inj.mp h])
  by_cases pos : 0 < x.toNat
  · exact ⟨x,pos,show f.eval x < UInt64.size by rw [ey]; exact y.toNat_lt_size⟩
  · exact ⟨z,by omega,show f.eval z < UInt64.size by rw [ew]; exact w.toNat_lt_size⟩

theorem eligible_factor (ok : factor .compare f = true) : factor .kernel f = true := by
  obtain ⟨zero,pos,small,_⟩ := of_decide_eq_true ok
  exact decide_eq_true ⟨zero,pos,small,Or.inl rfl⟩

theorem literals_commute (l : factor .compare f = true) (r : factor .kernel g = true) :
    scale f g.bias = scale g f.bias := by
  have a := (of_decide_eq_true l).1
  have b := (of_decide_eq_true r).1
  simp [scale,a,b,Nat.mul_comm]

theorem eligible_op (ok : combine .compare op f g = some z) (fits : Finite z) :
    combine .kernel op f g = some z := by
  have via := (AffineDAG.combine_ok ok).1
  have same : raw .kernel op f g = some z := by
    cases op <;> try contradiction
    · exact via
    · simp only [raw] at via ⊢
      split at via
      · rename_i yes
        rw [ite_eq_left (eligible_factor yes)]
        exact via
      · split at via
        · rename_i left
          rw [ite_eq_left (eligible_factor left)]
          split
          · rw [literals_commute left (by assumption)]
            exact via
          · exact via
        · contradiction
  simp [combine,same,guard,fits]

theorem extension (pass : Zyme.node (algebra .compare) s n = some u) :
    ∀ z ∈ s.checks, z ∈ u.checks := by
  cases n with
  | lit | slot => cases pass; exact fun _ h => h
  | bin =>
    obtain ⟨_,_,_,_,_,_,_,rfl⟩ := AffineDAG.binary pass
    exact fun _ h => List.mem_cons_of_mem _ h
  | root =>
    obtain ⟨_,_,_,rfl⟩ := AffineDAG.emitted pass
    exact fun _ h => h

theorem retained (run : ns.foldlM (Zyme.node (algebra .compare)) s = some v) :
    ∀ z ∈ s.checks, z ∈ v.checks := by
  induction ns generalizing s with
  | nil => cases run; exact fun _ h => h
  | cons n ns ih =>
    rw [List.foldlM_cons] at run
    obtain ⟨_,first,rest⟩ := Option.bind_eq_some_iff.mp run
    exact fun z hz => ih rest z (extension first _ hz)

theorem eligible_one (pass : Zyme.node (algebra .compare) s n = some u)
    (all : ∀ z ∈ u.checks, Finite z) :
    Zyme.node (algebra .kernel) s n = some u := by
  cases n with
  | lit | slot | root => exact pass
  | bin op a b =>
    obtain ⟨l,r,z,hl,hr,ty,step,rfl⟩ := AffineDAG.binary pass
    have fits := all z List.mem_cons_self
    unfold AffineDAG.At at hl hr
    simp only [Zyme.node,hl,hr,Option.bind_eq_bind,Option.bind_some,Zyme.binary,ty,ite_true,
      algebra,eligible_op step fits]
    rfl

theorem eligible_fold (run : ns.foldlM (Zyme.node (algebra .compare)) s = some v)
    (all : ∀ z ∈ v.checks, Finite z) :
    ns.foldlM (Zyme.node (algebra .kernel)) s = some v := by
  induction ns generalizing s with
  | nil => exact run
  | cons n ns ih =>
    rw [List.foldlM_cons] at run ⊢
    obtain ⟨_,first,rest⟩ := Option.bind_eq_some_iff.mp run
    rw [eligible_one first (fun z hz => all z (retained rest z hz))]
    exact ih rest

theorem activation (used : Zyme.used ns = true) (size : 2 ≤ ns.foldl Zyme.next 0)
    (positive : AffineDAG.classify .compare ns = some f)
    (ok : Safe x f) (pos : 0 < x.toNat) :
    AffineDAG.classify .kernel ns = some f := by
  obtain ⟨one,_,v,run,output⟩ := AffineDAG.classified.mp positive
  have all := (AffineDAG.checks_iff run used x).mpr (by simp [output,ok])
  exact AffineDAG.classified.mpr
    ⟨one,Or.inr size,v,eligible_fold run (fun z hz => finite_at (all z hz) pos),output⟩

theorem fast_iff (used : Zyme.used ns = true) (positive : AffineDAG.classify .compare ns = some f)
    (rich : Diverse h) (fit : Agrees (predictor f) h) :
    AffineDAG.classify .kernel ns = some f ↔ 2 ≤ ns.foldl Zyme.next 0 := by
  obtain ⟨x,pos,ok⟩ := nonzero rich fit
  exact ⟨fun yes => (AffineDAG.classified.mp yes).2.1.resolve_left (by decide),
    fun size => activation used size positive ok pos⟩

theorem zero_only (used : Zyme.used ns = true) (size : 2 ≤ ns.foldl Zyme.next 0)
    (positive : AffineDAG.classify .compare ns = some f)
    (slow : AffineDAG.classify .kernel ns = none) (fit : Agrees (predictor f) h) :
    ∀ a ∈ h, a.args = [0] := by
  intro a ha
  obtain ⟨x,y,hx,_,eq⟩ := successful (fit a ha)
  by_cases pos : 0 < x.toNat
  · have ok : Safe x f := by unfold Safe; rw [eq]; exact y.toNat_lt_size
    rw [activation used size positive ok pos] at slow
    contradiction
  · rw [hx,show x = 0 from UInt64.toNat_inj.mp (show x.toNat = 0 by omega)]

end Identification
