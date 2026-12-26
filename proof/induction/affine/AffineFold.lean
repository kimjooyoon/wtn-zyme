import AffineForm

namespace AffineDAG

open Zyme (Node State)
abbrev Reg := Zyme.Ty × Form
abbrev Sheet := State Form
def At (s : Sheet) (i : Nat) (p : Reg) := s.regs.reverse[i]? = some p

variable {mode : Mode} {s u v : Sheet} {i a b : Nat} {op : Zyme.Op} {p : Reg}
  {ns : List Node} {x : UInt64}

theorem inside (hit : At s i p) : i < s.regs.length := by
  simpa using (List.getElem?_eq_some_iff.mp hit).choose

theorem stored (hit : At s i p) : p ∈ s.regs := by
  exact List.mem_reverse.mp (List.mem_of_getElem? hit)

theorem binary (ok : Zyme.node (algebra mode) s (.bin op a b) = some u) :
    ∃ l r z, At s a l ∧ At s b r ∧ (l.1,r.1) = op.inputs ∧
      combine mode op l.2 r.2 = some z ∧
      u = ⟨(op.output,z)::s.regs,s.outputs,z::s.checks⟩ := by
  rw [Zyme.node] at ok
  obtain ⟨l,hl,rest⟩ := Option.bind_eq_some_iff.mp ok
  obtain ⟨r,hr,last⟩ := Option.bind_eq_some_iff.mp rest
  unfold Zyme.binary at last
  split at last
  · obtain ⟨z,hz,eq⟩ := Option.bind_eq_some_iff.mp last
    cases eq
    exact ⟨l,r,z,hl,hr,by assumption,hz,rfl⟩
  · contradiction

theorem emitted {ty : Zyme.Ty} (ok : Zyme.node (algebra mode) s (.root ty i) = some u) :
    ∃ p, At s i p ∧ p.1 = ty ∧ u = {s with outputs := p :: s.outputs} := by
  rw [Zyme.node] at ok
  obtain ⟨r,hr,last⟩ := Option.bind_eq_some_iff.mp ok
  unfold Zyme.output at last
  split at last
  · cases last
    exact ⟨r,hr,by assumption,rfl⟩
  · contradiction

def Known (mode : Mode) (x : UInt64) (s : Sheet) :=
  ∀ p ∈ s.outputs ++ s.regs, (mode = .kernel → Finite p.2) ∧ (Safe x p.2 ∨ p.2 ∈ s.checks)

theorem known_one (inv : Known mode x s) {n : Node} (ok : Zyme.node (algebra mode) s n = some u) :
    Known mode x u := by
  intro q member
  cases n with
  | lit k =>
    cases ok
    simp only [Zyme.push,List.mem_append,List.mem_cons,algebra] at member
    rcases member with old|rfl|old
    · exact inv q (List.mem_append_left _ old)
    · exact ⟨fun _ => ⟨show 0 < UInt64.size by decide,k.toNat_lt_size⟩,Or.inl (readable.mp (by rw [literal]; rfl))⟩
    · exact inv q (List.mem_append_right _ old)
  | slot j =>
    cases ok
    simp only [Zyme.push,List.mem_append,List.mem_cons,algebra] at member
    rcases member with old|rfl|old
    · exact inv q (List.mem_append_left _ old)
    · exact ⟨fun _ => by decide,Or.inl (readable.mp (by rw [argument]; rfl))⟩
    · exact inv q (List.mem_append_right _ old)
  | root ty j =>
    obtain ⟨r,hit,_,rfl⟩ := emitted ok
    simp only [List.cons_append,List.mem_cons] at member
    rcases member with rfl|old
    · exact inv _ (List.mem_append_right _ (stored hit))
    · exact inv q old
  | bin op a b =>
    obtain ⟨_,_,z,_,_,_,raw,rfl⟩ := binary ok
    simp only [List.mem_append,List.mem_cons] at member
    by_cases fresh : q = (op.output,z)
    · subst q
      exact ⟨(combine_ok raw).2,Or.inr List.mem_cons_self⟩
    · have old : q ∈ s.outputs ++ s.regs := by simpa [fresh] using member
      have yes := inv q old
      exact ⟨yes.1,yes.2.imp_right (List.mem_cons_of_mem _)⟩

theorem known (x : UInt64) (ok : ns.foldlM (Zyme.node (algebra mode)) s = some v)
    (inv : Known mode x s) : Known mode x v := by
  induction ns generalizing s with
  | nil => cases ok; exact inv
  | cons n ns ih =>
    rw [List.foldlM_cons] at ok
    obtain ⟨_,first,rest⟩ := Option.bind_eq_some_iff.mp ok
    exact ih rest (known_one inv first)

def reg (x : UInt64) (p : Reg) : Zyme.Ty × Zyme.Value := (p.1,read x p.2)

def decode (x : UInt64) (s : Sheet) : State Zyme.Value :=
  ⟨s.regs.map (reg x),s.outputs.map (reg x),s.checks.map (read x)⟩

def unary : Node → Prop
  | .slot j => j = 0
  | _ => True

theorem slots (ns : List Node) (k : Nat)
    (ok : ns.foldl (fun i n => match n with
      | .slot j => max i (j.toNat + 1)
      | _ => i) k ≤ 1) :
    k ≤ 1 ∧ ∀ n ∈ ns, unary n := by
  induction ns generalizing k with
  | nil => exact ⟨ok,by simp⟩
  | cons n ns ih =>
    rw [List.foldl_cons] at ok
    obtain ⟨small,rest⟩ := ih _ ok
    rw [List.forall_mem_cons]
    refine ⟨?_,?_,rest⟩
    · cases n <;> simp only at small <;> omega
    · cases n with
      | slot j =>
        change max k (j.toNat + 1) ≤ 1 at small
        exact UInt8.toNat_inj.mp (show j.toNat = 0 by omega)
      | _ => trivial

theorem access (hit : At s i p) (x : UInt64) :
    (decode x s).regs.reverse[i]? = some (reg x p) := by
  simp only [decode,← List.map_reverse,List.getElem?_map,show s.regs.reverse[i]? = some p from hit]
  rfl

theorem translated {n : Node} (ρ : Zyme.Inputs) (one : unary n)
    (ok : Zyme.node (algebra mode) s n = some u) :
    Zyme.node (Zyme.concrete ρ) (decode (ρ 0) s) n = some (decode (ρ 0) u) := by
  cases n with
  | lit k =>
    cases ok
    simp [Zyme.node,Zyme.concrete,Zyme.push,decode,reg,algebra,literal]
  | slot j =>
    change j = 0 at one
    subst j
    cases ok
    simp [Zyme.node,Zyme.concrete,Zyme.push,decode,reg,algebra,argument]
  | root ty j =>
    obtain ⟨r,hit,eq,rfl⟩ := emitted ok
    rw [Zyme.node,access hit]
    simp only [Option.bind_eq_bind,Option.bind_some,Zyme.output]
    rw [ite_eq_left (show (reg (ρ 0) r).1 = ty from eq)]
    rfl
  | bin op a b =>
    obtain ⟨l,r,z,hl,hr,eq,raw,rfl⟩ := binary ok
    rw [Zyme.node,access hl,access hr]
    simp only [Option.bind_eq_bind,Option.bind_some,Zyme.binary,reg,eq,ite_true,Zyme.concrete,
      interpret raw]
    rfl

theorem evaluate (ρ : Zyme.Inputs) (one : ∀ n ∈ ns, unary n)
    (ok : ns.foldlM (Zyme.node (algebra mode)) s = some v) :
    ns.foldlM (Zyme.node (Zyme.concrete ρ)) (decode (ρ 0) s) = some (decode (ρ 0) v) := by
  induction ns generalizing s with
  | nil => cases ok; rfl
  | cons n ns ih =>
    rw [List.foldlM_cons] at ok ⊢
    obtain ⟨_,first,rest⟩ := Option.bind_eq_some_iff.mp ok
    rw [translated ρ (one _ List.mem_cons_self) first]
    exact ih (List.forall_mem_cons.mp one).2 rest

end AffineDAG
