import Machine

namespace Zyme

inductive Symbol where
  | lit (x : UInt64)
  | slot (i : UInt8)
  | ref (id : Nat)
  deriving DecidableEq

structure Rule where
  op : Op
  left : Symbol
  right : Symbol
  deriving DecidableEq

abbrev Table := List Rule

def Symbol.bound : Symbol → Nat
  | .ref i => i + 1
  | _ => 0

def closed : Table → Bool
  | [] => true
  | r :: rs =>
    decide (r.left.bound ≤ rs.length ∧ r.right.bound ≤ rs.length) && closed rs

def lookup (r : Rule) : Table → Option Symbol
  | [] => none
  | h :: t => if r = h then some (.ref t.length) else lookup r t

def read (ρ : Inputs) (v : List Value) : Symbol → Value
  | .lit x => some x
  | .slot i => some (ρ i)
  | .ref i => v[i]?.join

def solve (ρ : Inputs) : Table → List Value
  | [] => []
  | r :: rs =>
    let v := solve ρ rs
    v ++ [applyOp r.op (read ρ v r.left) (read ρ v r.right)]

theorem solve_length (ρ : Inputs) (t : Table) : (solve ρ t).length = t.length := by
  induction t <;> simp_all [solve]

theorem stable (ρ : Inputs) (v : List Value) (a : Symbol) (h : a.bound ≤ v.length) (x : Value) :
    read ρ (v ++ [x]) a = read ρ v a := by
  cases a with
  | ref i =>
    simp only [Symbol.bound] at h
    simp [read, List.getElem?_append_left h]
  | _ => rfl

theorem lookup_sound (ρ : Inputs) {t : Table} {r : Rule} {a : Symbol}
    (wf : closed t = true) (ok : lookup r t = some a) :
    a.bound ≤ t.length ∧ r.left.bound ≤ t.length ∧ r.right.bound ≤ t.length ∧
    read ρ (solve ρ t) a =
      applyOp r.op (read ρ (solve ρ t) r.left) (read ρ (solve ρ t) r.right) := by
  induction t with
  | nil => contradiction
  | cons k t ih =>
    simp only [closed, Bool.and_eq_true, decide_eq_true_eq] at wf
    rw [lookup] at ok
    split at ok
    · subst k
      obtain ⟨⟨hl, hr⟩, _⟩ := wf
      cases ok
      refine ⟨Nat.le_refl _, Nat.le.step hl, Nat.le.step hr, ?_⟩
      rw [solve, stable ρ _ r.left (by rw [solve_length]; exact hl),
        stable ρ _ r.right (by rw [solve_length]; exact hr)]
      rw [read, List.getElem?_append_right (by simp [solve_length])]
      simp [solve_length]
    · obtain ⟨ha, hl, hr, eq⟩ := ih wf.2 ok
      refine ⟨Nat.le.step ha, Nat.le.step hl, Nat.le.step hr, ?_⟩
      rw [solve, stable ρ _ _ (by rw [solve_length]; exact ha),
        stable ρ _ r.left (by rw [solve_length]; exact hl),
        stable ρ _ r.right (by rw [solve_length]; exact hr), eq]

def reduce (t : Table) (op : Op) (x y : Symbol) : Option Symbol :=
  match x, y with
  | .lit a, .lit b =>
    if op.output = .num then (compute op a b).map Symbol.lit else lookup ⟨op, x, y⟩ t
  | _, _ => lookup ⟨op, x, y⟩ t

def symbolic (t : Table) : Algebra Symbol := ⟨.lit, .slot, reduce t⟩

def realize (ρ : Inputs) (t : Table) := read ρ (solve ρ t)

theorem reduce_sound (ρ : Inputs) {t : Table} (wf : closed t = true)
    {op : Op} {x y z : Symbol} (h : reduce t op x y = some z) :
    realize ρ t z = applyOp op (realize ρ t x) (realize ρ t y) := by
  unfold reduce at h
  split at h
  · split at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨v, hv, rfl⟩ := h
      simp [realize, read, applyOp, hv]
    · exact (lookup_sound ρ wf h).2.2.2
  · exact (lookup_sound ρ wf h).2.2.2

def valueOf (ρ : Inputs) (t : Table) (v : Ty × Symbol) : Ty × Value :=
  (v.1, realize ρ t v.2)

def decodeState (ρ : Inputs) (t : Table) (s : State Symbol) : State Value :=
  ⟨s.regs.map (valueOf ρ t), s.outputs.map (valueOf ρ t), s.checks.map (realize ρ t)⟩

theorem step_sound (ρ : Inputs) {t : Table} (wf : closed t = true)
    {s u : State Symbol} {i : Inst} (ok : step (symbolic t) s i = some u) :
    step (concrete ρ) (decodeState ρ t s) i = some (decodeState ρ t u) := by
  obtain ⟨regs, out, checks⟩ := s
  cases i with
  | lit x | slot x => cases ok; rfl
  | pick d =>
    simp [step, Option.bind_eq_some_iff] at ok
    obtain ⟨ty, x, hx, rfl⟩ := ok
    simp [decodeState, step, push, hx]
  | drop =>
    cases regs with
    | nil => contradiction
    | cons a r => cases ok; rfl
  | emit ty =>
    match regs with
    | [] => contradiction
    | (t', x) :: r =>
      simp [step, output] at ok
      obtain ⟨rfl, rfl⟩ := ok
      simp [step, output, decodeState, valueOf]
  | bin op =>
    match regs with
    | [] | [_] => contradiction
    | (b, y) :: (a, x) :: r =>
      simp [step, binary, symbolic, Option.bind_eq_some_iff] at ok
      obtain ⟨types, z, hz, rfl⟩ := ok
      simp [step, binary, decodeState, valueOf, concrete, types, reduce_sound ρ wf hz]

theorem run_sound (ρ : Inputs) {t : Table} (wf : closed t = true)
    {s u : State Symbol} {code : List Inst}
    (ok : code.foldlM (step (symbolic t)) s = some u) :
    code.foldlM (step (concrete ρ)) (decodeState ρ t s) = some (decodeState ρ t u) := by
  induction code generalizing s with
  | nil => cases ok; rfl
  | cons i r ih =>
    rw [List.foldlM_cons] at ok
    obtain ⟨v, hv, rest⟩ := Option.bind_eq_some_iff.mp ok
    rw [List.foldlM_cons, step_sound ρ wf hv]
    exact ih rest

theorem dag_sound (ρ : Inputs) {t : Table} (wf : closed t = true)
    {s u : State Symbol} {code : List Node}
    (ok : code.foldlM (node (symbolic t)) s = some u) :
    code.foldlM (node (concrete ρ)) (decodeState ρ t s) = some (decodeState ρ t u) := by
  rw [← lower_correct] at ok ⊢
  simpa [decodeState] using run_sound ρ wf ok

def covers (a b : List Symbol) : Bool :=
  a.all fun x => x.bound == 0 || b.contains x

def agree (a b : State Symbol) : Bool :=
  decide (a.outputs = b.outputs) && covers a.checks b.checks && covers b.checks a.checks

theorem covers_sound (ρ : Inputs) (t : Table) {a b : List Symbol} (h : covers a b = true)
    (ok : (b.map (realize ρ t)).all Option.isSome = true) :
    (a.map (realize ρ t)).all Option.isSome = true := by
  simp only [List.all_map, List.all_eq_true, Function.comp_apply] at ok ⊢
  intro x hx
  have hx' := List.all_eq_true.mp h x hx
  simp only [Bool.or_eq_true, beq_iff_eq, List.contains_iff_mem] at hx'
  rcases hx' with total | mem
  · cases x <;> simp_all [Symbol.bound, realize, read]
  · exact ok x mem

abbrev Result := Option (List (Ty × UInt64))

def observe : State Value → Result :=
  Option.map (fun u : State Value => u.outputs.reverse.map fun x => (x.1, x.2.getD 0)) ∘ keep

theorem agree_sound (ρ : Inputs) (t : Table) {a b : State Symbol} (ok : agree a b = true) :
    observe (decodeState ρ t a) = observe (decodeState ρ t b) := by
  simp only [agree, Bool.and_eq_true, decide_eq_true_eq] at ok
  obtain ⟨⟨same, ab⟩, ba⟩ := ok
  have eq := Bool.eq_iff_iff.mpr ⟨covers_sound ρ t ba, covers_sound ρ t ab⟩
  simp only [observe, Function.comp_apply, keep, decodeState, eq, same]
  cases (b.checks.map (realize ρ t)).all Option.isSome <;> rfl

theorem strict_observe (ρ : Inputs) (code : List Inst) :
    (code.foldlM (step (concrete ρ)) {}).bind observe =
      (code.foldlM (step (strict ρ)) {}).map (fun s => s.outputs.reverse) := by
  unfold observe
  rw [← Option.map_bind]
  change ((code.foldlM (step (concrete ρ)) (liftRegs {})).bind keep).map _ = _
  rw [strict_run]
  simp [Function.comp_def, liftRegs, List.map_reverse]

def evalDag (ρ : Inputs) (g : List Node) : Result :=
  (g.foldlM (node (strict ρ)) {}).map (fun s => s.outputs.reverse)

def evalStack (ρ : Inputs) (code : List Inst) : Result :=
  (code.foldlM (step (strict ρ)) {}).map (fun s => s.outputs.reverse)

theorem dag_observe (ρ : Inputs) (g : List Node) :
    (g.foldlM (node (concrete ρ)) {}).bind observe = evalDag ρ g := by
  unfold evalDag
  rw [← lower_correct, ← lower_correct]
  exact strict_observe ρ (lower 0 g)

def validate (t : Table) (job : List Node) (src : List Inst) (plan : List Node) : Option Unit := do
  guard (closed t)
  let j ← job.foldlM (node (symbolic t)) {}
  let s ← src.foldlM (step (symbolic t)) {}
  let p ← plan.foldlM (node (symbolic t)) {}
  guard (!j.outputs.isEmpty)
  guard s.regs.isEmpty
  guard (agree j s)
  guard (agree j p)

theorem validate_sound {t : Table} {job plan : List Node} {src : List Inst}
    (ok : validate t job src plan = some ()) (ρ : Inputs) :
    evalDag ρ job = evalStack ρ src ∧ evalDag ρ job = evalDag ρ plan := by
  simp [validate, Option.bind_eq_some_iff, guard] at ok
  obtain ⟨wf, j, hj, s, hs, p, hp, _, _, js, jp⟩ := ok
  have j' : job.foldlM (node (concrete ρ)) {} = some (decodeState ρ t j) :=
    dag_sound ρ wf hj
  have s' : src.foldlM (step (concrete ρ)) {} = some (decodeState ρ t s) :=
    run_sound ρ wf hs
  have p' : plan.foldlM (node (concrete ρ)) {} = some (decodeState ρ t p) :=
    dag_sound ρ wf hp
  unfold evalStack
  rw [← dag_observe, ← dag_observe, ← strict_observe, j', p', s']
  exact ⟨agree_sound ρ t js, agree_sound ρ t jp⟩

end Zyme
