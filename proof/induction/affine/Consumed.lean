import AffineFold

namespace AffineDAG

open Zyme (Node)
def refs : Node → List Nat
  | .bin _ l r => [l,r]
  | .root _ i => [i]
  | _ => []

def Consumed (s : Sheet) (ns : List Node) (v : Sheet) :=
  ∀ i, s.regs.length ≤ i → i < v.regs.length → i ∈ ns.flatMap refs

structure Needed (x : UInt64) (s : Sheet) (ns : List Node) (v : Sheet) : Prop where
  read : ∀ i ∈ ns.flatMap refs, ∀ p, At s i p → Safe x p.2
  roots : ∀ p ∈ s.outputs, Safe x p.2
  checks : ∀ z ∈ v.checks, z ∈ s.checks ∨ Safe x z

variable {mode : Mode} {s u v : Sheet} {n : Node} {i : Nat} {p : Reg}
  {ns : List Node} {x : UInt64}

theorem previous (ok : Zyme.node (algebra mode) s n = some u) :
    ∀ i ∈ refs n, i < s.regs.length := by
  cases n with
  | lit | slot => simp [refs]
  | bin =>
    obtain ⟨l,r,z,hl,hr,_⟩ := binary ok
    simp [refs,inside hl,inside hr]
  | root =>
    obtain ⟨r,hit,_⟩ := emitted ok
    simp [refs,inside hit]

theorem suffix (ok : Zyme.node (algebra mode) s n = some u)
    (all : Consumed s (n::ns) v) : Consumed u ns v := by
  intro i lower upper
  have before : s.regs.length ≤ i := by
    rw [Zyme.node_height ok] at lower
    cases n <;> simp [Zyme.next] at lower <;> omega
  have hit := all i before upper
  rw [List.flatMap_cons,List.mem_append] at hit
  exact hit.resolve_left fun h => Nat.not_lt_of_ge before (previous ok i h)

theorem seen (ok : Zyme.node (algebra mode) s n = some u) (hit : At s i p) :
    At u i p := by
  have keep : ∀ r : Reg, (r::s.regs).reverse[i]? = some p := by
    intro r
    rw [List.reverse_cons,List.getElem?_append_left (by simpa using inside hit)]
    exact hit
  cases n with
  | lit | slot => cases ok; exact keep _
  | bin =>
    obtain ⟨_,_,_,_,_,_,_,rfl⟩ := binary ok
    exact keep _
  | root =>
    obtain ⟨_,_,_,rfl⟩ := emitted ok
    exact hit

theorem advance (ok : Zyme.node (algebra mode) s n = some u)
    (all : Consumed s (n::ns) v)
    (run : ns.foldlM (Zyme.node (algebra mode)) u = some v)
    (tail : Needed x u ns v) : Needed x s (n::ns) v := by
  have past : ∀ i ∈ ns.flatMap refs, ∀ p, At s i p → Safe x p.2 :=
    fun i h p hit => tail.read i h p (seen ok hit)
  cases n with
  | lit | slot =>
    cases ok
    exact ⟨by simpa [refs] using past,tail.roots,tail.checks⟩
  | root ty j =>
    obtain ⟨r,hit,_,rfl⟩ := emitted ok
    obtain ⟨head,rest⟩ := List.forall_mem_cons.mp tail.roots
    refine ⟨?_,rest,tail.checks⟩
    simp only [List.flatMap_cons,refs,List.cons_append,List.nil_append,List.forall_mem_cons]
    refine ⟨?_,past⟩
    intro p hp
    have same : p = r := Option.some.inj (hp.symm.trans hit)
    exact same.symm ▸ head
  | bin op l r =>
    obtain ⟨a,b,z,ha,hb,_,step,rfl⟩ := binary ok
    have future : s.regs.length ∈ ns.flatMap refs := by
      have size : s.regs.length < v.regs.length := by
        rw [Zyme.dag_height run]
        have inc : ∀ (xs : List Node) (k : Nat), k ≤ xs.foldl Zyme.next k := by
          intro xs
          induction xs with
          | nil => exact fun _ => Nat.le_refl _
          | cons h t ih =>
            intro k
            exact Nat.le_trans (by cases h <;> simp [Zyme.next] : k ≤ Zyme.next k h) (ih _)
        exact inc _ (s.regs.length + 1)
      have ref := all _ (Nat.le_refl _) size
      rw [List.flatMap_cons,List.mem_append] at ref
      exact ref.resolve_left fun h => Nat.lt_irrefl _ (previous ok _ h)
    have safe : Safe x z := by
      apply tail.read s.regs.length future (op.output,z)
      simp [At]
    have parents := (operation step x).1 safe
    refine ⟨?_,tail.roots,?_⟩
    · simp only [List.flatMap_cons,refs,List.cons_append,List.nil_append,List.forall_mem_cons]
      refine ⟨?_,?_,past⟩
      · intro p hp
        have same : p = a := Option.some.inj (hp.symm.trans ha)
        exact same.symm ▸ parents.1
      · intro p hp
        have same : p = b := Option.some.inj (hp.symm.trans hb)
        exact same.symm ▸ parents.2
    · intro f hf
      rcases tail.checks f hf with mem|good
      · rcases List.mem_cons.mp mem with rfl|old
        · exact Or.inr safe
        · exact Or.inl old
      · exact Or.inr good

theorem needed (run : ns.foldlM (Zyme.node (algebra mode)) s = some v)
    (all : Consumed s ns v) (roots : ∀ p ∈ v.outputs, Safe x p.2) :
    Needed x s ns v := by
  induction ns generalizing s with
  | nil =>
    cases run
    exact ⟨by simp,roots,fun _ h => Or.inl h⟩
  | cons n ns ih =>
    rw [List.foldlM_cons] at run
    obtain ⟨u,first,rest⟩ := Option.bind_eq_some_iff.mp run
    exact advance first all rest (ih rest (suffix first all))

theorem covered (run : ns.foldlM (Zyme.node (algebra mode)) {} = some v)
    (used : Zyme.used ns = true) : Consumed {} ns v := by
  intro i _ hi
  rw [Zyme.dag_height run] at hi
  have r := List.all_eq_true.mp used i (List.mem_range.mpr hi)
  exact List.contains_iff_mem.mp r

theorem checks_iff (run : ns.foldlM (Zyme.node (algebra mode)) {} = some v)
    (used : Zyme.used ns = true) (x : UInt64) :
    (∀ z ∈ v.checks, Safe x z) ↔ (∀ p ∈ v.outputs, Safe x p.2) := by
  constructor
  · intro all p hp
    have k := known x run (by simp [Known])
    exact (k p (List.mem_append_left _ hp)).2.elim id (all _)
  · intro good z hz
    exact ((needed run (covered run used) good).checks z hz).resolve_left (by simp)

theorem numeric {f : Form} (run : ns.foldlM (Zyme.node (algebra mode)) {} = some v)
    (used : Zyme.used ns = true) (one : Zyme.arity ns = 1)
    (out : v.outputs = [(.num,f)]) (ρ : Zyme.Inputs) :
    Zyme.evalDag ρ ns = (read (ρ 0) f).map (fun y => [(.num,y)]) := by
  have same := evaluate ρ (slots ns 0 (Nat.le_of_eq one)).2 run
  have ready : (decode (ρ 0) v).checks.all Option.isSome = true ↔ Safe (ρ 0) f := by
    simp only [decode,List.all_eq_true,List.forall_mem_map,readable,checks_iff run used,out]
    simp
  rw [← Zyme.dag_observe,show ns.foldlM (Zyme.node (Zyme.concrete ρ)) {} =
    some (decode (ρ 0) v) from same]
  simp only [Option.bind_some,Zyme.observe,Function.comp_apply,Zyme.keep,ready,← readable]
  cases yes : read (ρ 0) f <;> simp [decode,reg,out,yes]

end AffineDAG
