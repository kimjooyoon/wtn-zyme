import Compiler

namespace Adaptive.Direct

open Zyme

def selfTest : Option (List Nat) → Bool
  | some [op,x,y] => decide ((op = 35 ∨ op = 40) ∧ x = y)
  | _ => false

def pattern (code : Rows) : Rows → Bool
  | [[9,k,0],[0,a,0],[0,b,0],[0,c,0],[0,d,0]] =>
    decide (code.length = 5 ∧ selfTest code[k]? = true ∧ code[a]? = some [10,0,0] ∧
      code[b]? = some [10,1,0] ∧ code[c]? = some [10,2,0] ∧ code[d]? = some [10,3,0])
  | _ => false

def detects (q : Packet) (width : Nat) (seed : Book.Row) (mask : Nat) : Bool :=
  decide (width = 4 ∧ seed = [] ∧ mask ≠ 0 ∧ pattern q.code q.roots = true)

theorem mapped {α β : Type} {f : α → Option β} {xs : List α} {ys : List β}
    (h : xs.mapM f = some ys) :
    ys.length = xs.length ∧ ∀ i : Nat, ys[i]? = xs[i]?.bind f := by
  induction xs generalizing ys with
  | nil =>
    simp at h
    subst ys
    simp
  | cons x xs ih =>
    simp [Option.bind_eq_some_iff] at h
    obtain ⟨y,hx,zs,hz,rfl⟩ := h
    obtain ⟨len,eq⟩ := ih hz
    refine ⟨congrArg Nat.succ len,?_⟩
    intro i
    cases i
    · exact hx.symm
    · exact eq _

theorem test_node {r : Option (List Nat)} (h : selfTest r = true) :
    ∃ op i, (op = Op.ge ∨ op = Op.eq) ∧ r.bind reg = some (.bin op i i) := by
  unfold selfTest at h
  split at h
  · rename_i op x y
    simp only [decide_eq_true_eq] at h
    obtain ⟨sign,rfl⟩ := h
    rcases sign with rfl|rfl
    · exact ⟨.ge,x,Or.inl rfl,rfl⟩
    · exact ⟨.eq,x,Or.inr rfl,rfl⟩
  · contradiction

def Simple : Node → Prop
  | .slot _ => True
  | .bin op x y => (op = .ge ∨ op = .eq) ∧ x = y
  | _ => False

theorem coverage {ns : List Node} {k a b c d i : Nat} {op : Op}
    (len : ns.length = 5) (sign : op = .ge ∨ op = .eq)
    (test : ns[k]? = some (.bin op i i)) (ha : ns[a]? = some (.slot 0))
    (hb : ns[b]? = some (.slot 1)) (hc : ns[c]? = some (.slot 2))
    (hd : ns[d]? = some (.slot 3)) : ∀ n ∈ ns, Simple n := by
  let required := [Node.bin op i i,.slot 0,.slot 1,.slot 2,.slot 3]
  have distinct : required.Nodup := by simp [required]
  have cover : required ⊆ ns := by
    simp only [required,List.cons_subset]
    exact ⟨List.mem_of_getElem? test,List.mem_of_getElem? ha,List.mem_of_getElem? hb,
      List.mem_of_getElem? hc,List.mem_of_getElem? hd,List.nil_subset _⟩
  intro n hn
  have present : n ∈ required := by
    apply Classical.byContradiction
    intro missing
    have many : (n :: required).Nodup := List.nodup_cons.mpr ⟨missing,distinct⟩
    have le := many.length_le_of_subset (List.cons_subset.mpr ⟨hn,cover⟩)
    simp [required,len] at le
  simp only [required,List.mem_cons,List.not_mem_nil,or_false] at present
  rcases present with rfl|rfl|rfl|rfl|rfl <;> simp [Simple,sign]

theorem executable (ρ : Inputs) {q : Packet} (h : check q = some ()) :
    ∃ ns rs s, q.code.mapM reg = some ns ∧ q.roots.mapM root = some rs ∧
      ns.foldlM (node (concrete ρ)) {} = some s := by
  simp [check,parsePlan,validate,Option.bind_eq_some_iff,guard] at h
  obtain ⟨j,_,src,_,plan,⟨ns,hn,rs,hr,rfl⟩,t,_,_,_,_,_,_,wf,_,_,_,_,u,hu,_⟩ := h
  have run := dag_sound ρ wf hu
  rw [List.foldlM_append] at run
  obtain ⟨v,hv,_⟩ := Option.bind_eq_some_iff.mp run
  exact ⟨ns,rs,v,hn,hr,hv⟩

def expected (ρ : Inputs) : Node → Ty × Value
  | .slot i => (.num,some (ρ i))
  | _ => (.bit,some 1)

def Models (ρ : Inputs) (ns : List Node) (s : State Value) :=
  s.regs.reverse = ns.map (expected ρ) ∧ s.outputs = [] ∧ s.checks.all Option.isSome = true

theorem total_test {ρ : Inputs} {ns : List Node} {s t : State Value} {op : Op} {i : Nat}
    (ok : Models ρ ns s) (sign : op = .ge ∨ op = .eq)
    (h : node (concrete ρ) s (.bin op i i) = some t) :
    Models ρ (ns ++ [.bin op i i]) t := by
  obtain ⟨regs,out,checks⟩ := ok
  cases read : s.regs.reverse[i]? with
  | none => simp [node,read] at h
  | some pair =>
    have mem := List.mem_of_getElem? read
    rw [regs] at mem
    obtain ⟨n,_,rfl⟩ := List.mem_map.mp mem
    have value : ∃ x, (expected ρ n).2 = some x := by cases n <;> exact ⟨_,rfl⟩
    obtain ⟨x,hx⟩ := value
    rcases sign with rfl|rfl <;>
      simp [node,read,binary,concrete,applyOp,hx,compute,Op.output] at h <;>
      obtain ⟨_,rfl⟩ := h <;> simp [Models,expected,regs,out,checks] <;> rfl

theorem evaluation (ρ : Inputs) {ns : List Node} {s : State Value}
    (simple : ∀ n ∈ ns, Simple n)
    (h : ns.foldlM (node (concrete ρ)) {} = some s) : Models ρ ns s := by
  revert simple h
  rw [← List.reverse_reverse ns]
  induction ns.reverse generalizing s with
  | nil =>
    intro _ h
    cases h
    exact ⟨rfl,rfl,rfl⟩
  | cons n ns ih =>
    intro simple h
    rw [List.reverse_cons] at simple h ⊢
    rw [List.foldlM_append] at h
    obtain ⟨t,ht,step⟩ := Option.bind_eq_some_iff.mp h
    have before := ih (fun j hj => simple j (List.mem_append_left _ hj)) ht
    have kind := simple n (by simp)
    simp only [List.foldlM_cons,List.foldlM_nil,bind_pure] at step
    cases n with
    | slot i =>
      cases step
      obtain ⟨regs,out,checks⟩ := before
      simp [Models,push,concrete,expected,regs,out,checks]
    | bin op i j =>
      obtain ⟨sign,rfl⟩ := kind
      exact total_test before sign step
    | _ => contradiction

def forward (ρ : Inputs) : Zyme.Result :=
  some [(.bit,1),(.num,ρ 0),(.num,ρ 1),(.num,ρ 2),(.num,ρ 3)]

def outputs (k a b c d : Nat) : List Node :=
  [.root .bit k,.root .num a,.root .num b,.root .num c,.root .num d]

theorem roots_forward {ρ : Inputs} {ns : List Node} {s : State Value}
    {k a b c d i : Nat} {op : Op}
    (run : ns.foldlM (node (concrete ρ)) {} = some s) (model : Models ρ ns s)
    (test : ns[k]? = some (.bin op i i)) (ha : ns[a]? = some (.slot 0))
    (hb : ns[b]? = some (.slot 1)) (hc : ns[c]? = some (.slot 2))
    (hd : ns[d]? = some (.slot 3)) :
    evalDag ρ (ns ++ outputs k a b c d) = forward ρ := by
  obtain ⟨regs,out,checks⟩ := model
  rw [← dag_observe,List.foldlM_append,run]
  simp [outputs,List.foldlM_cons,node,regs,test,ha,hb,hc,hd,expected,output,
    Zyme.observe,keep,checks,out,forward]

theorem meaning_eq {q : Packet} (valid : check q = some ()) (hot : pattern q.code q.roots = true) :
    meaning q = forward := by
  funext ρ
  obtain ⟨ns,rs,s,hn,hr,run⟩ := executable ρ valid
  have parsed : parsePlan q.code q.roots = some (ns ++ rs) := by simp [parsePlan,hn,hr]
  simp only [meaning,parsed,Option.bind_eq_bind,Option.bind_some]
  obtain ⟨len,lookup⟩ := mapped hn
  unfold pattern at hot
  split at hot
  · rename_i k a b c d shape
    rw [shape] at hr
    have rsEq : rs = outputs k a b c d := Option.some.inj hr.symm
    rw [rsEq]
    obtain ⟨size,g,h0,h1,h2,h3⟩ := of_decide_eq_true hot
    obtain ⟨op,i,sign,eq⟩ := test_node g
    have test : ns[k]? = some (.bin op i i) := (lookup k).trans eq
    have ha : ns[a]? = some (.slot 0) := by rw [lookup,h0]; rfl
    have hb : ns[b]? = some (.slot 1) := by rw [lookup,h1]; rfl
    have hc : ns[c]? = some (.slot 2) := by rw [lookup,h2]; rfl
    have hd : ns[d]? = some (.slot 3) := by rw [lookup,h3]; rfl
    have simple := coverage (len.trans size) sign test ha hb hc hd
    exact roots_forward run (evaluation ρ simple run) test ha hb hc hd
  · contradiction

open Book

def wire (e : Event) : Row := [e.op,e.who,e.arg,e.n]

def bypass (mask : Nat) : Policy Row Event := fun _ _ e =>
  if gate mask e then .inr (some (e,[])) else .inl 26

theorem route (mask : Nat) (last : Row) {e : Event} (h : e.fits = true) :
    policy forward mask [] last (wire e) = bypass mask [] last e := by
  obtain ⟨op,who,arg,n⟩ := e
  obtain ⟨ho,hw,ha,hn⟩ := of_decide_eq_true h
  change choose mask 0 (some [(.bit,1),(.num,UInt64.ofNat op),(.num,UInt64.ofNat who),
      (.num,UInt64.ofNat arg),(.num,UInt64.ofNat n)]) = _
  simp only [choose,List.map_cons,List.map_nil,List.drop_zero,
    UInt64.toNat_ofNat_of_lt' ho, UInt64.toNat_ofNat_of_lt' hw,
    UInt64.toNat_ofNat_of_lt' ha, UInt64.toNat_ofNat_of_lt' hn]
  rfl

theorem run (engine : Engine D) (mask : Nat) (d : D) (last : Row) (idx : Nat)
    (xs : List Event) (h : xs.all Event.fits = true) :
    drive engine (policy forward mask) d ⟨[],last,idx⟩ (xs.map wire) =
      drive engine (bypass mask) d ⟨[],last,idx⟩ xs := by
  induction xs generalizing d last idx with
  | nil => rfl
  | cons e xs ih =>
    simp only [List.all_cons,Bool.and_eq_true] at h
    cases g : gate mask e <;>
      simp [drive,route mask last h.1,bypass,g,Control.receive,ih _ _ _ h.2]

def Preserved (q : Packet) (seed : Row) (mask : Nat) :=
  ∀ (D : Type) (engine : Engine D) (d : D) (last : Row) (idx : Nat) (xs : List Event),
    xs.all Event.fits = true →
    let interpreted := fun k => drive engine (policy k mask) d ⟨seed,last,idx⟩ (xs.map wire)
    let fast := drive engine (bypass mask) d ⟨seed,last,idx⟩ xs
    interpreted (job q) = fast ∧ interpreted (invoke q) = fast ∧ interpreted (meaning q) = fast

theorem direct {q : Packet} {width : Nat} {seed : Row} {mask : Nat}
    (valid : check q = some ()) (hot : detects q width seed mask = true) :
    width = 4 ∧ seed = [] ∧ mask ≠ 0 ∧ Preserved q seed mask := by
  obtain ⟨rfl,rfl,hmask,pat⟩ := of_decide_eq_true hot
  refine ⟨rfl,rfl,hmask,?_⟩
  intro D engine d last idx xs fit
  have cert := check_sound q valid
  rw [job_meaning cert,implementation cert,meaning_eq valid pat]
  have same := run engine mask d last idx xs fit
  exact ⟨same,same,same⟩

end Adaptive.Direct
