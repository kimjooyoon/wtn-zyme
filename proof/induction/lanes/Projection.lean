import Mask

namespace Lanes

abbrev Env (m : Nat) := Ix m → Zyme.Inputs
abbrev Values := List (Zyme.Ty × UInt64)

def assemble [Inhabited α] (f : Ix m → Option α) : Option (Ix m → α) :=
  if (List.finRange (8*m)).all (fun i => (f i).isSome) then some (fun i => (f i).getD default)
  else none

theorem assembled [Inhabited α] {f : Ix m → Option α} {v : Ix m → α} :
    assemble f = some v ↔ ∀ i, f i = some (v i) := by
  unfold assemble
  constructor
  · split
    · rename_i ok
      intro eq i
      cases eq
      have yes := List.all_eq_true.mp ok i (List.mem_finRange i)
      cases h : f i <;> simp_all
    · intro eq; contradiction
  · intro yes
    simp [yes]

theorem absent [Inhabited α] {f : Ix m → Option α} :
    assemble f = none ↔ ∃ i, f i = none := by
  simp [assemble,List.all_eq_true,List.mem_finRange]

def Aligned (view : Ix m → α → β) (wide : Option α) (rows : Ix m → Option β) : Prop :=
  match wide with
  | none => ∃ i, rows i = none
  | some v => ∀ i, rows i = some (view i v)

theorem align_bind {x : Option α} {xs : Ix m → Option β}
    {read : Ix m → α → β} {write : Ix m → γ → δ}
    {next : α → Option γ} {step : Ix m → β → Option δ}
    (first : Aligned read x xs)
    (rest : ∀ a, Aligned write (next a) (fun i => step i (read i a))) :
    Aligned write (x.bind next) (fun i => (xs i).bind (step i)) := by
  cases x with
  | none =>
    obtain ⟨i,fail⟩ := first
    exact ⟨i,by simp [fail]⟩
  | some v =>
    change ∀ i, xs i = some (read i v) at first
    simpa only [first,Option.bind_some] using rest v

theorem align_assemble [Inhabited α] {wide : Option (Ix m → α)} {rows : Ix m → Option α}
    (agree : Aligned (fun i v => v i) wide rows) : wide = assemble rows := by
  cases wide with
  | none => exact (absent.mpr agree).symm
  | some v => exact (assembled.mpr agree).symm

def vectorOp (op : Zyme.Op) (x y : Vec m) : Option (Vec m) :=
  match op with
  | .add => checked true x y
  | .sub => checked false x y
  | f => assemble fun i => Zyme.compute f (x i) (y i)

theorem checked_aligned (add : Bool) (x y : Vec m) :
    Aligned (fun i v => v i) (checked add x y)
      (fun i => Zyme.compute (kind add) (x i) (y i)) := by
  cases eq : checked add x y with
  | some v => exact checked_iff.mp eq
  | none =>
    apply detected.mp
    intro clear
    rw [checked,ite_eq_left clear] at eq
    contradiction

theorem op_exact (op : Zyme.Op) (x y : Vec m) :
    vectorOp op x y = assemble (fun i => Zyme.compute op (x i) (y i)) := by
  cases op
  · exact align_assemble (checked_aligned true x y)
  · exact align_assemble (checked_aligned false x y)
  all_goals rfl

theorem op_aligned (op : Zyme.Op) (x y : Vec m) :
    Aligned (fun i v => v i) (vectorOp op x y)
      (fun i => Zyme.compute op (x i) (y i)) := by
  rw [op_exact]
  cases eq : assemble (fun i => Zyme.compute op (x i) (y i)) with
  | none => exact absent.mp eq
  | some => exact assembled.mp eq

def algebra (ρ : Env m) : Zyme.Algebra (Vec m) :=
  ⟨fun x _ => x,fun s i => ρ i s,vectorOp⟩

abbrev Reg (m : Nat) := Zyme.Ty × Vec m
abbrev Entry := Zyme.Ty × UInt64

def lane (i : Ix m) (p : Reg m) : Entry := (p.1,p.2 i)
def project (i : Ix m) (s : Zyme.State (Vec m)) : Zyme.State UInt64 :=
  ⟨s.regs.map (lane i),s.outputs.map (lane i),s.checks.map (fun f => f i)⟩

theorem access (pos : 0 < m) (s : Zyme.State (Vec m)) (n : Nat) :
    Aligned lane s.regs.reverse[n]? (fun i => (project i s).regs.reverse[n]?) := by
  simp only [project,← List.map_reverse,List.getElem?_map]
  cases s.regs.reverse[n]? with
  | none => exact ⟨⟨0,by omega⟩,rfl⟩
  | some => exact fun _ => rfl

theorem binary (pos : 0 < m) (ρ : Env m) (s : Zyme.State (Vec m)) (op : Zyme.Op) (x y : Reg m) :
    Aligned project (Zyme.binary (algebra ρ) s op x y)
      (fun i => Zyme.binary (Zyme.strict (ρ i)) (project i s) op (lane i x) (lane i y)) := by
  by_cases ok : (x.1,y.1) = op.inputs
  · simp only [Zyme.binary,lane,ok,ite_true,algebra,Zyme.strict,Option.bind_eq_bind]
    exact align_bind (op_aligned op x.2 y.2) (fun _ _ => rfl)
  · simp only [Zyme.binary,lane,ok,ite_false]
    exact ⟨⟨0,by omega⟩,rfl⟩

theorem emit (pos : 0 < m) (s : Zyme.State (Vec m)) (ty : Zyme.Ty) (x : Reg m) :
    Aligned project (Zyme.output s ty x)
      (fun i => Zyme.output (project i s) ty (lane i x)) := by
  by_cases ok : x.1 = ty <;> simp only [Zyme.output,lane,ok,ite_true,ite_false]
  · subst ty; exact fun _ => rfl
  · exact ⟨⟨0,by omega⟩,rfl⟩

theorem one (pos : 0 < m) (ρ : Env m) (s : Zyme.State (Vec m)) (n : Zyme.Node) :
    Aligned project (Zyme.node (algebra ρ) s n)
      (fun i => Zyme.node (Zyme.strict (ρ i)) (project i s) n) := by
  cases n with
  | lit | slot => exact fun _ => rfl
  | bin op a b =>
    simp only [Zyme.node,Option.bind_eq_bind]
    exact align_bind (access pos s a) (fun x =>
      align_bind (access pos s b) (fun y => binary pos ρ s op x y))
  | root ty id =>
    simp only [Zyme.node,Option.bind_eq_bind]
    exact align_bind (access pos s id) (emit pos s ty)

theorem execution (pos : 0 < m) (ρ : Env m) (s : Zyme.State (Vec m)) (ns : List Zyme.Node) :
    Aligned project (ns.foldlM (Zyme.node (algebra ρ)) s)
      (fun i => ns.foldlM (Zyme.node (Zyme.strict (ρ i))) (project i s)) := by
  induction ns generalizing s with
  | nil => exact fun _ => rfl
  | cons n ns ih =>
    simp only [List.foldlM_cons,Option.bind_eq_bind]
    exact align_bind (one pos ρ s n) ih

def evaluate (ns : List Zyme.Node) (ρ : Env m) : Option (Ix m → Values) := do
  let s ← ns.foldlM (Zyme.node (algebra ρ)) {}
  return fun i => (project i s).outputs.reverse

theorem projection (pos : 0 < m) (ρ : Env m) (ns : List Zyme.Node) :
    evaluate ns ρ = assemble (fun i => Zyme.evalDag (ρ i) ns) := by
  apply align_assemble
  have h := execution pos ρ {} ns
  unfold evaluate Zyme.evalDag
  simp only [Option.bind_eq_bind]
  cases result : ns.foldlM (Zyme.node (algebra ρ)) {} with
  | none =>
    rw [result] at h
    obtain ⟨i,failed⟩ := h
    exact ⟨i,by change ns.foldlM (Zyme.node (Zyme.strict (ρ i))) {} = none at failed; simp [failed]⟩
  | some s =>
    rw [result] at h
    intro i
    have ok := h i
    change ns.foldlM (Zyme.node (Zyme.strict (ρ i))) {} = some (project i s) at ok
    simp [ok]

theorem succeeds (pos : 0 < m) {ρ : Env m} {ns : List Zyme.Node} {values : Ix m → Values} :
    evaluate ns ρ = some values ↔ ∀ i, Zyme.evalDag (ρ i) ns = some (values i) := by
  rw [projection pos,assembled]

theorem fails (pos : 0 < m) {ρ : Env m} {ns : List Zyme.Node} :
    evaluate ns ρ = none ↔ ∃ i, Zyme.evalDag (ρ i) ns = none := by
  rw [projection pos,absent]

end Lanes
