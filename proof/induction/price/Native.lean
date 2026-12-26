import Closure

namespace Price

open Zyme

structure File where
  pc : Nat
  regs : List UInt64
  out : List UInt64

def write (f : File) (x : UInt64) : File :=
  ⟨f.pc + 1,f.regs.set f.pc x,f.out⟩

def advance (ρ : Inputs) (f : File) : Node → Option File
  | .lit x => some (write f x)
  | .slot i => if i.toNat < 4 then some (write f (ρ i)) else none
  | .bin op a b => do
    let value ← compute op (← f.regs[a]?) (← f.regs[b]?)
    return write f value
  | .root _ i => do return {f with out := f.out ++ [← f.regs[i]?]}

def layout (s : State UInt64) (k : Nat) : File :=
  ⟨s.regs.length,s.regs.reverse.map Prod.snd ++ List.replicate k 0,s.outputs.reverse.map Prod.snd⟩

def types (s : State UInt64) := s.regs.reverse.map Prod.fst

def valid (t : List Ty) : Node → Bool
  | .lit _ => true
  | .slot i => decide (i.toNat < 4)
  | .bin op a b => decide (t[a]? = some op.inputs.1 ∧ t[b]? = some op.inputs.2)
  | .root ty i => decide (t[i]? = some ty)

def extend (t : List Ty) : Node → List Ty
  | .lit _ | .slot _ => t ++ [.num]
  | .bin op .. => t ++ [op.output]
  | .root .. => t

def typed (t : List Ty) : List Node → Bool
  | [] => true
  | n :: ns => valid t n && typed (extend t n) ns

def reserve (k : Nat) : Node → Nat
  | .root .. => k
  | _ => k + 1

def cells : List Node → Nat
  | [] => 0
  | n :: ns => reserve (cells ns) n

def native (ρ : Inputs) (ns : List Node) : Option (List UInt64) :=
  (ns.foldlM (advance ρ) ⟨0,List.replicate (cells ns) 0,[]⟩).map File.out

def words (r : Result) := r.map (List.map Prod.snd)

theorem fetch {s : State UInt64} {i : Nat} {t : Ty}
    (h : (types s)[i]? = some t) (k : Nat) :
    ∃ x, s.regs.reverse[i]? = some (t,x) ∧ (layout s k).regs[i]? = some x := by
  rw [types,List.getElem?_map] at h
  obtain ⟨⟨u,x⟩,hx,rfl⟩ := Option.map_eq_some_iff.mp h
  have hi := (List.getElem?_eq_some_iff.mp hx).choose
  refine ⟨x,hx,?_⟩
  rw [layout,List.getElem?_append_left (by simpa only [List.length_map] using hi),
    List.getElem?_map,hx]
  rfl

theorem store (s : State UInt64) (k : Nat) (t : Ty) (x : UInt64) :
    write (layout s (k+1)) x = layout (push s (t,x)) k := by
  simp [layout,write,push,List.replicate_succ]

theorem instruction (ρ : Inputs) (s : State UInt64) (k : Nat) {n : Node}
    (h : valid (types s) n = true) :
    advance ρ (layout s (reserve k n)) n =
      (node (strict ρ) s n).map (fun u => layout u k) ∧
    ∀ u, node (strict ρ) s n = some u → types u = extend (types s) n := by
  cases n with
  | lit x =>
    refine ⟨store s k .num x |> congrArg some,?_⟩
    intro u hu
    cases hu
    simp [types,extend,push]
  | slot i =>
    have hi := of_decide_eq_true h
    refine ⟨?_,?_⟩
    · rw [advance,ite_eq_left hi]
      exact congrArg some (store s k .num (ρ i))
    · intro u hu
      cases hu
      simp [types,extend,push]
  | root t i =>
    obtain ⟨x,hx,reg⟩ := fetch (of_decide_eq_true h) k
    simp [advance,node,output,hx,reg,types,extend,reserve]
    simp [layout]
  | bin op a b =>
    obtain ⟨ha,hb⟩ := of_decide_eq_true h
    obtain ⟨x,hx,rx⟩ := fetch ha (k+1)
    obtain ⟨y,hy,ry⟩ := fetch hb (k+1)
    simp only [reserve,advance,node,rx,ry,hx,hy,Option.bind_eq_bind,Option.bind_some,binary,
      ite_true,strict]
    cases compute op x y with
    | none => simp
    | some z =>
      refine ⟨congrArg some (store s k op.output z),?_⟩
      simp [types,extend]

theorem registers (ρ : Inputs) (s : State UInt64) {ns : List Node}
    (h : typed (types s) ns = true) :
    ns.foldlM (advance ρ) (layout s (cells ns)) =
      (ns.foldlM (node (strict ρ)) s).map (fun u => layout u 0) := by
  induction ns generalizing s with
  | nil => rfl
  | cons n ns ih =>
    obtain ⟨validHead,rest⟩ := Bool.and_eq_true_iff.mp h
    obtain ⟨same,shape⟩ := instruction ρ s (cells ns) validHead
    rw [cells,List.foldlM_cons,List.foldlM_cons,same]
    cases hn : node (strict ρ) s n with
    | none => rfl
    | some u => exact ih u (by rw [shape _ hn]; exact rest)

theorem native_correct {ns : List Node} (h : typed [] ns = true) (ρ : Inputs) :
    native ρ ns = words (evalDag ρ ns) := by
  have eq := registers ρ {} h
  change (ns.foldlM (advance ρ) (layout {} (cells ns))).map File.out = _
  rw [eq,words,evalDag]
  cases ns.foldlM (node (strict ρ)) {} <;> rfl

theorem forward_read :
    let ρ : Inputs := fun _ => 0
    let ns : List Node := [.bin .add 0 0,.root .num 0]
    typed [] ns = false ∧ native ρ ns = some [0] ∧ evalDag ρ ns = none := by decide +kernel

end Price
