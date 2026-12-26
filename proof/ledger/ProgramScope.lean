import CommitView

namespace Book.CommitView
open Matched Held

variable {compact : Bool} {permit : Nat → Bool} {a : Authority} {s : Store}
  {rev es : List Event} {claims : List Nat} {qs : List Query}
variable {cycle : List Query} {total : Nat}

structure Interval where
  low : Nat
  high : Nat

def Interval.has (r : Interval) (x : Nat) := r.low ≤ x ∧ x ≤ r.high
def Interval.covers (r : Interval) : Option Interval → Prop
  | none => True
  | some s => r.low ≤ s.low ∧ s.high ≤ r.high

def includeId (x : Nat) : Option Interval → Option Interval
  | none => some ⟨x,x⟩
  | some s => some ⟨min s.low x, max s.high x⟩

theorem interval_exact (r : Interval) (x : Nat) (s : Option Interval) :
    r.covers (includeId x s) ↔ r.covers s ∧ r.has x := by
  cases s <;> simp [includeId, Interval.covers, Interval.has, Nat.le_min, Nat.max_le,
    and_assoc, and_left_comm, and_comm]

def bits (need grant : Nat) := need &&& grant = need

theorem bits_exact (need grant : Nat) : bits need grant ↔
    ∀ i, need.testBit i = true → grant.testBit i = true := by
  constructor
  · intro h i mem
    have aux := congrArg (fun n : Nat => n.testBit i) h
    simpa only [Nat.testBit_and, mem, Bool.true_and] using aux
  · intro h
    apply Nat.eq_of_testBit_eq
    intro i
    cases hi : need.testBit i with
    | true => simp [Nat.testBit_and, hi, h i hi]
    | false => simp [Nat.testBit_and, hi]

theorem bits_add (need grant k : Nat) :
    bits (need ||| (1 <<< k)) grant ↔ bits need grant ∧ grant.testBit k = true := by
  simp only [bits_exact, Nat.testBit_or, Nat.one_shiftLeft, Nat.testBit_two_pow,
    Bool.or_eq_true, decide_eq_true_eq]
  constructor
  · intro h
    exact ⟨fun i hi => h i (.inl hi), h k (.inr rfl)⟩
  · rintro ⟨h,b⟩ i (hi|rfl)
    · exact h i hi
    · exact b

structure Grant where
  mask : Nat
  actors : Interval
  claims : Interval
  recipients : Interval
  step : Nat

def Grant.authority (g : Grant) : Authority :=
  ⟨fun e => g.mask.testBit e.op &&
    decide (g.actors.low ≤ e.who ∧ e.who ≤ g.actors.high) &&
    (if e.op = 5 ∨ e.op = 6 then decide (g.claims.low ≤ e.arg ∧ e.arg ≤ g.claims.high) else true) &&
    (if e.op = 7 then decide (g.recipients.low ≤ e.arg ∧ e.arg ≤ g.recipients.high) else true), g.step⟩

def Grant.reader (g : Grant) (who : Nat) :=
  g.mask.testBit 0 && decide (g.actors.low ≤ who ∧ who ≤ g.actors.high)

structure Need where
  mask : Nat
  actors : Option Interval
  claims : Option Interval
  recipients : Option Interval
  step : Nat
  amount : Nat
  count : Nat

def initial : Need := ⟨1,none,none,none,0,0,0⟩

def Need.write (b : Need) (e : Event) : Need :=
  ⟨b.mask ||| (1 <<< e.op), includeId e.who b.actors,
   if e.op = 5 ∨ e.op = 6 then includeId e.arg b.claims else b.claims,
   if e.op = 7 then includeId e.arg b.recipients else b.recipients,
   max b.step e.n, b.amount + e.n, b.count + 1⟩

def Need.read (b : Need) (q : Query) : Need := { b with actors := includeId q.1 b.actors }

def Need.fits (b : Need) (g : Grant) : Prop :=
  bits b.mask g.mask ∧ g.actors.covers b.actors ∧ g.claims.covers b.claims ∧
    g.recipients.covers b.recipients ∧ b.step ≤ g.step

theorem write_fits (g : Grant) (b : Need) (e : Event) (ok : 2 ≤ e.op ∧ e.op ≤ 7) :
    (b.write e).fits g ↔ b.fits g ∧ ScopeOK g.authority e := by
  simp only [Need.write, Need.fits, ScopeOK, Grant.authority, bits_add, ok.1, ok.2, Nat.max_le]
  split <;> split <;> simp [interval_exact, Interval.has, and_assoc, and_left_comm, and_comm]

theorem write_fold (g : Grant) (b : Need) (ok : ∀ e ∈ es, 2 ≤ e.op ∧ e.op ≤ 7) :
    let f := es.foldl Need.write b
    (f.fits g ↔ b.fits g ∧ ∀ e ∈ es, ScopeOK g.authority e) ∧
    f.amount = b.amount + debit es ∧ f.count = b.count + es.length := by
  induction es generalizing b with
  | nil => simp [debit]
  | cons e es ih =>
    obtain ⟨h,u,v⟩ := ih (b.write e) (fun x hx => ok x (List.mem_cons_of_mem e hx))
    simp only [List.foldl_cons, h, write_fits g b e (ok e (by simp)), List.forall_mem_cons, u, v]
    simp [Need.write, debit, Nat.add_assoc, Nat.add_comm, Nat.add_left_comm, and_assoc]

theorem read_fold (g : Grant) (b : Need) :
    let f := qs.foldl Need.read b
    (f.fits g ↔ b.fits g ∧ ∀ q ∈ qs, g.actors.has q.1) ∧
    f.amount = b.amount ∧ f.count = b.count := by
  induction qs generalizing b with
  | nil => simp
  | cons q qs ih =>
    obtain ⟨h,u,v⟩ := ih (b.read q)
    simp only [List.foldl_cons, h, u, v, List.forall_mem_cons]
    simp [Need.fits, Need.read, interval_exact, and_assoc, and_left_comm, and_comm]

theorem initial_fits (g : Grant) : initial.fits g ↔ g.mask.testBit 0 = true := by
  simp [initial, Need.fits, Interval.covers, bits]

def within (g : Grant) (s : Store) (es : List Event) (qs : List Query) :=
  let b := qs.foldl Need.read (es.foldl Need.write initial)
  b.fits g ∧ b.amount ≤ s.balance ∧ b.count ≤ s.writes

instance (r : Interval) (xs : Option Interval) : Decidable (r.covers xs) := by
  cases xs <;> unfold Interval.covers <;> infer_instance

instance (g : Grant) (s : Store) (es : List Event) (qs : List Query) :
    Decidable (within g s es qs) := by
  unfold within
  dsimp only [Need.fits, bits]
  infer_instance

theorem scope_exact (g : Grant)
    (ok : ∀ e ∈ es, 2 ≤ e.op ∧ e.op ≤ 7)
    (pos : 0 < cycle.length) (fit : cycle.length ≤ total) (cap : total ≤ limit) :
    within g s es cycle ↔
      allowedReads g.reader (expand cycle total) = true ∧
      (∀ e ∈ es, ScopeOK g.authority e) ∧ debit es ≤ s.balance ∧ es.length ≤ s.writes := by
  obtain ⟨hw,aw,cw⟩ := write_fold g initial ok
  obtain ⟨hr,ar,cr⟩ := read_fold (qs := cycle) g (es.foldl Need.write initial)
  have qmem : ∃ q, q ∈ cycle := by
    cases cycle with
    | nil => simp at pos
    | cons q _ => exact ⟨q, by simp⟩
  have rights :
      cycle.all (fun q => g.reader q.1) = true ↔
        g.mask.testBit 0 = true ∧ ∀ q ∈ cycle, g.actors.has q.1 := by
    simp only [List.all_eq_true, Grant.reader, Bool.and_eq_true, decide_eq_true_eq]
    obtain ⟨q,hq⟩ := qmem
    exact ⟨fun h => ⟨(h q hq).1, fun i hi => (h i hi).2⟩, fun h i hi => ⟨h.1,h.2 i hi⟩⟩
  simp only [within, hr, ar, cr, hw, aw, cw, initial_fits, cycle_permit pos fit cap, rights]
  simp [initial, and_assoc, and_left_comm, and_comm]

theorem scope_refusal (g : Grant)
    (ok : ∀ e ∈ es, 2 ≤ e.op ∧ e.op ≤ 7)
    (pos : 0 < cycle.length) (fit : cycle.length ≤ total) (cap : total ≤ limit)
    (refused : ¬ within g s es cycle) :
    execute compact g.reader g.authority s rev es claims (expand cycle total) = (s, none) := by
  by_cases reads : allowedReads g.reader (expand cycle total) = true
  · apply atomic_reject
    left
    intro ready
    exact refused ((scope_exact g ok pos fit cap).mpr
      ⟨reads,ready.2.2.2.2.2.1,ready.2.2.2.2.1,ready.2.2.2.1⟩)
  · simp [execute, reads]

theorem guarded_program (g : Grant) (w : Writes) (n : Nat)
    (ok : ∀ e ∈ w.emit n, 2 ≤ e.op ∧ e.op ≤ 7)
    (pos : 0 < cycle.length) (fit : cycle.length ≤ total) (cap : total ≤ limit) :
    (if within g s (w.emit n) cycle then
      program true g.reader g.authority s rev w n claims cycle total else (s,none)) =
    execute true g.reader g.authority s rev (w.emit n) claims (expand cycle total) := by
  split
  · exact program_view _ _ pos fit cap
  · exact (scope_refusal g ok pos fit cap ‹_›).symm

end Book.CommitView
