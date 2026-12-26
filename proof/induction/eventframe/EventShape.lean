import Fused
import Streaming

namespace EventFrame

open Zyme (Packet Node Ty)
open Lanes (Values plan dag job)

abbrev Fault := Nat × Nat
abbrev cost := 4194304

def wrong (r : List Nat) := r.head? != some 0

def gate (p : Packet) (count : Nat) : Option Fault :=
  if p.roots.length ≠ 4 then some (26,p.roots.length)
  else if count = 0 ∨ Book.limit < count ∨ cost / count < p.code.length + p.roots.length then
    some (4,count)
  else (p.roots.findIdx? wrong).map (26,·)

def Admitted (p : Packet) (n : Nat) :=
  p.roots.length = 4 ∧ 1 ≤ n ∧ n ≤ Book.limit ∧
    (p.code.length + p.roots.length) * n ≤ cost ∧ ∀ r ∈ p.roots, wrong r = false

variable {p : Packet} {n : Nat} {ns : List Node} {ρ : Zyme.Inputs} {v : Values}

theorem admission : gate p n = none ↔ Admitted p n := by
  unfold gate Admitted
  split
  · simp_all
  · rename_i width
    split
    · rename_i fail
      simp only [reduceCtorEq,false_iff]
      rintro ⟨_,pos,bounded,budget,_⟩
      have le := (Nat.le_div_iff_mul_le pos).mpr budget
      omega
    · rename_i h
      have pos : 0 < n := by omega
      simp only [Option.map_eq_none_iff,List.findIdx?_eq_none_iff]
      have le := (Nat.le_div_iff_mul_le (x := p.code.length + p.roots.length)
        (y := cost) pos).mp (by omega)
      exact ⟨fun ok => ⟨by omega,pos,by omega,le,ok⟩,fun ok => ok.2.2.2.2⟩

theorem order (width : p.roots.length = 4) (live : 1 ≤ n) (count : n ≤ Book.limit)
    (budget : (p.code.length + p.roots.length) * n ≤ cost) (i : Nat) :
    gate p n = some (26,i) ↔
      ∃ h, wrong p.roots[i] = true ∧ ∀ j : Nat, ∀ _ : j < i, ¬wrong p.roots[j] = true := by
  have le := (Nat.le_div_iff_mul_le live).mpr budget
  have room : ¬(n = 0 ∨ Book.limit < n ∨ cost / n < p.code.length + p.roots.length) := by omega
  rw [gate,ite_eq_right (by simp [width]),ite_eq_right room]
  simp only [Option.map_eq_some_iff,Prod.mk.injEq,true_and,exists_eq_right]
  exact List.findIdx?_eq_some_iff_getElem

def tag : Node → Option Ty
  | .root t _ => some t
  | _ => none

theorem registers {code : Zyme.Rows} (ok : code.mapM Zyme.reg = some ns) :
    ns.filterMap tag = [] := by
  induction code generalizing ns with
  | nil => cases ok; rfl
  | cons a code ih =>
    rw [List.mapM_cons] at ok
    obtain ⟨x,h,rest⟩ := Option.bind_eq_some_iff.mp ok
    obtain ⟨xs,pair,eq⟩ := Option.bind_eq_some_iff.mp rest
    cases eq
    have empty : tag x = none := by
      unfold Zyme.reg at h
      split at h
      · obtain ⟨_,_,rfl⟩ := Option.map_eq_some_iff.mp h; rfl
      · obtain ⟨_,_,rfl⟩ := Option.map_eq_some_iff.mp h; rfl
      · obtain ⟨_,_,out⟩ := Option.bind_eq_some_iff.mp h; cases out; rfl
      · contradiction
    simp only [List.filterMap_cons,empty,ih pair]

theorem numeric {roots : Zyme.Rows} (ok : roots.mapM Zyme.root = some ns)
    (tags : ∀ r ∈ roots, wrong r = false) :
    ns.filterMap tag = List.replicate roots.length .num := by
  induction roots generalizing ns with
  | nil => cases ok; rfl
  | cons a rs ih =>
    obtain ⟨this,later⟩ := List.forall_mem_cons.mp tags
    rw [List.mapM_cons] at ok
    obtain ⟨x,h,rest⟩ := Option.bind_eq_some_iff.mp ok
    obtain ⟨xs,pair,eq⟩ := Option.bind_eq_some_iff.mp rest
    cases eq
    have num : tag x = some .num := by
      unfold Zyme.root at h
      split at h
      · cases h; rfl
      · contradiction
      · contradiction
    simp only [List.filterMap_cons,num,ih pair later,List.length_cons,List.replicate_succ]

theorem shape (cert : Zyme.check p = some ()) (passed : gate p n = none) :
    (plan p).filterMap tag = List.replicate 4 .num := by
  obtain ⟨width,_,_,_,yes⟩ := admission.mp passed
  have parsed := (Lanes.valid cert).parsed
  simp only [Zyme.parsePlan,Option.bind_eq_bind,Option.bind_eq_some_iff,
    Option.pure_def,Option.some.injEq] at parsed
  obtain ⟨xs,hx,ys,hy,eq⟩ := parsed
  rw [← eq,List.filterMap_append,registers hx,List.nil_append,numeric hy yes,width]

theorem output_tags {s t : Zyme.State UInt64}
    (ok : ns.foldlM (Zyme.node (Zyme.strict ρ)) s = some t) :
    t.outputs.reverse.map Prod.fst = s.outputs.reverse.map Prod.fst ++ ns.filterMap tag := by
  induction ns generalizing s with
  | nil => cases ok; simp
  | cons a xs ih =>
    rw [List.foldlM_cons] at ok
    obtain ⟨u,h,rest⟩ := Option.bind_eq_some_iff.mp ok
    rw [ih rest,List.filterMap_cons]
    cases a with
    | lit | slot => cases h; rfl
    | bin =>
      simp only [Zyme.node,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
      obtain ⟨_,_,_,_,operation⟩ := h
      unfold Zyme.binary at operation
      split at operation
      · obtain ⟨_,_,eq⟩ := Option.bind_eq_some_iff.mp operation
        cases eq; rfl
      · contradiction
    | root =>
      obtain ⟨_,_,out⟩ := Option.bind_eq_some_iff.mp h
      unfold Zyme.output at out
      split at out
      · rename_i same
        cases out
        simp [same,tag]
      · contradiction

def event : Values → Option Book.Event
  | [(.num,op),(.num,who),(.num,arg),(.num,amt)] =>
    some ⟨op.toNat,who.toNat,arg.toNat,amt.toNat⟩
  | _ => none

theorem fits {e : Book.Event} (h : event v = some e) : e.fits = true := by
  unfold event at h
  split at h
  · cases h
    simp [Book.Event.fits,UInt64.toNat_lt_size]
  · contradiction

theorem event_of_tags (tags : v.map Prod.fst = List.replicate 4 .num) :
    ∃ e, event v = some e := by
  simp only [List.replicate_succ,List.replicate_zero,List.map_eq_cons_iff,List.map_eq_nil_iff] at tags
  obtain ⟨⟨_,a⟩,_,rfl,rfl,⟨_,b⟩,_,rfl,rfl,⟨_,c⟩,_,rfl,rfl,⟨_,d⟩,_,rfl,rfl,rfl⟩ := tags
  exact ⟨_,rfl⟩

theorem typed (cert : Zyme.check p = some ()) (passed : gate p n = none)
    (ok : dag (plan p) ρ = some v) : ∃ e, event v = some e := by
  obtain ⟨s,run,rfl⟩ := Option.map_eq_some_iff.mp ok
  apply event_of_tags
  rw [output_tags run,shape cert passed]
  rfl

end EventFrame
