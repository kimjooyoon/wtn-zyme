import Rewards

namespace Ordered

structure Row where
  phase : Nat
  method : Nat
  session : Bool
  red : Bool
  calls : Nat
  bytes : Nat
  lookup : Nat
  delivery : Nat
  green : Nat
  start : Nat
  stop : Nat
  delivered : Nat
  accepted : Nat
  claimed : Option Bool
  deriving DecidableEq

abbrev Item := Option Row

inductive Bin where
  | before
  | atEnd
  | after
  deriving DecidableEq

abbrev fields (r : Row) : Prop :=
  r.phase ≤ 3 ∧ r.method ≤ 4 ∧ r.calls < 2^64 ∧ r.bytes < 2^64 ∧ r.lookup < 2^64 ∧
  r.green < 2^64 ∧ r.accepted < 2^64 ∧ r.delivery ≤ r.green ∧ r.start < r.stop ∧
  r.stop ≤ r.delivered ∧ r.delivered ≤ r.accepted

abbrev apart (r : Row) := r.stop ≤ r.green ∨ r.green ≤ r.start

abbrev matchesOrder (r : Row) :=
  r.claimed = some (decide (r.green ≤ r.start)) ∧ (r.phase = 3 ↔ r.green ≤ r.start)

def classify : Item → Sum Nat Bin
  | none => .inl 27
  | some r =>
    if fields r ∧ apart r then
      if matchesOrder r then
        .inr (if r.green ≤ r.start then .after else if r.stop = r.green then .atEnd else .before)
      else .inl 31
    else .inl 27

def describes (r : Row) : Bin → Prop
  | .before => r.stop < r.green ∧ r.phase < 3 ∧ r.claimed = some false
  | .atEnd => r.stop = r.green ∧ r.phase < 3 ∧ r.claimed = some false
  | .after => r.green ≤ r.start ∧ r.phase = 3 ∧ r.claimed = some true

theorem partition (r : Row) (k : Bin) :
    classify (some r) = .inr k ↔ fields r ∧ describes r k := by
  cases k <;> simp only [classify,describes] <;> grind

theorem rejection (r : Row) (code : Nat) :
    classify (some r) = .inl code ↔
    (code = 27 ∧ ¬(fields r ∧ apart r)) ∨
    (code = 31 ∧ fields r ∧ apart r ∧ ¬matchesOrder r) := by
  unfold classify
  grind

structure Counts where
  before : Nat
  atEnd : Nat
  after : Nat
  deriving DecidableEq

def Counts.zero : Counts := ⟨0,0,0⟩
def Counts.total (s : Counts) := s.before + s.atEnd + s.after

def Counts.add (s t : Counts) : Counts :=
  ⟨s.before+t.before,s.atEnd+t.atEnd,s.after+t.after⟩

def Counts.bump (s : Counts) : Bin → Counts
  | .before => {s with before := s.before+1}
  | .atEnd => {s with atEnd := s.atEnd+1}
  | .after => {s with after := s.after+1}

abbrev Fault := Nat × Nat
abbrev Result := Sum Fault Counts

def run (i : Nat) (s : Counts) : List Item → Result
  | [] => .inr s
  | x :: xs =>
    match classify x with
    | .inl e => .inl (e,i)
    | .inr k => run (i+1) (s.bump k) xs

def valid (xs : List Item) : Prop := ∀ x ∈ xs, ∃ k, classify x = .inr k

def tally (xs : List Item) (k : Bin) :=
  xs.countP (fun x => decide (classify x = .inr k))

def counts (xs : List Item) : Counts := ⟨tally xs .before,tally xs .atEnd,tally xs .after⟩

variable {xs ys : List Item} {s t : Counts} {i e j : Nat}

theorem clean :
    run i s xs = .inr t ↔ valid xs ∧ s.add (counts xs) = t := by
  induction xs generalizing i s with
  | nil => simp [run,valid,Counts.add,counts,tally]
  | cons x xs ih =>
    have split : valid (x :: xs) ↔ (∃ k, classify x = .inr k) ∧ valid xs := by
      simp [valid]
    cases h : classify x with
    | inl e => simp [run,h,split]
    | inr k =>
      have plus : (s.bump k).add (counts xs) = s.add (counts (x :: xs)) := by
        cases k <;> simp [Counts.bump,Counts.add,counts,tally,h,Nat.add_assoc,Nat.add_comm]
      simp [run,h,split,ih,plus]

theorem total (ok : run i s xs = .inr t) : t.total = s.total + xs.length := by
  induction xs generalizing i s with
  | nil => simp [run] at ok; simp [ok]
  | cons x xs ih =>
    cases h : classify x with
    | inl e => simp [run,h] at ok
    | inr k =>
      simp [run,h] at ok
      rw [ih ok,List.length_cons]
      cases k <;> simp only [Counts.total,Counts.bump] <;> omega

theorem reordered (p : xs.Perm ys) (ok : run i s xs = .inr t) :
    run i s ys = .inr t := by
  obtain ⟨hv,ht⟩ := clean.mp ok
  apply clean.mpr
  refine ⟨fun x hx => hv x (p.mem_iff.mpr hx),?_⟩
  have h : counts xs = counts ys := by
    simp only [counts,tally,p.countP_eq]
  rwa [← h]

end Ordered

run_cmd Rewards.audit [``Ordered.partition,``Ordered.rejection,``Ordered.clean,``Ordered.total,
  ``Ordered.reordered]
