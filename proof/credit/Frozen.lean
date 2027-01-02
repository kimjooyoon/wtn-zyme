import Status

namespace Credit

structure Candidate where
  need : Nat
  event : Nat
  gross : Nat
  fee : Nat

abbrev Book := List Candidate

inductive Outcome where
  | hold | prior | limit | record

def overlaps (a b : Candidate) : Bool :=
  decide (a.need = b.need ∨ a.event = b.event)

def decideRow (h : Book) (c : Candidate) (eligible room : Bool) : Outcome :=
  if !eligible || decide (c.gross ≤ c.fee) then .hold
  else if h.any (overlaps c) then .prior
  else if room then .record else .limit

def post (h : Book) (c : Candidate) : Outcome → Book
  | .record => c :: h
  | _ => h

def attempt (h : Book) (c : Candidate) (eligible room : Bool) :=
  post h c (decideRow h c eligible room)

theorem first_accepted (h : Book) (c : Candidate) (p b : Bool)
    (yes : decideRow h c p b = .record) :
    p = true ∧ c.fee < c.gross ∧ h.any (overlaps c) = false ∧ b = true := by
  unfold decideRow at yes
  split at yes
  · contradiction
  · rename_i ok
    split at yes
    · contradiction
    · rename_i fresh
      cases b <;> simp_all [Nat.not_le]

theorem rejected_preserves (h : Book) (c : Candidate) (p b : Bool)
    (no : decideRow h c p b ≠ .record) : attempt h c p b = h := by
  unfold attempt
  cases hd : decideRow h c p b <;> simp_all [post]

theorem repeat_prior (h : Book) (c : Candidate) (p b room : Bool)
    (yes : decideRow h c p b = .record) :
    decideRow (attempt h c p b) c p room = .prior := by
  obtain ⟨ok,lt,_,_⟩ := first_accepted h c p b yes
  rw [attempt, yes, post]
  simp [decideRow, ok, Nat.not_le.mpr lt, overlaps]

theorem same_origin_no_debit (h later : Book) (c d : Candidate) (p b q r : Bool)
    (yes : decideRow h c p b = .record)
    (same : c.need = d.need ∨ c.event = d.event) :
    attempt (later ++ attempt h c p b) d q r = later ++ attempt h c p b := by
  have recorded : attempt h c p b = c :: h := by rw [attempt, yes, post]
  rw [recorded]
  apply rejected_preserves
  have seen : (later ++ c :: h).any (overlaps d) = true := by
    apply List.any_eq_true.mpr
    exact ⟨c, by simp, decide_eq_true (same.imp Eq.symm Eq.symm)⟩
  unfold decideRow
  rw [ite_eq_left seen]
  split <;> simp

structure Balance where
  reserve : Nat
  fees : Nat
  earned : Nat
deriving DecidableEq

def booked (s : Balance) (c : Candidate) : Balance :=
  ⟨s.reserve - c.gross, s.fees + c.fee, s.earned + (c.gross - c.fee)⟩

theorem conserved (h : Book) (s : Balance) (c : Candidate) (p b : Bool)
    (yes : decideRow h c p b = .record) (funded : c.gross ≤ s.reserve) :
    let t := booked s c
    t.reserve + t.fees + t.earned = s.reserve + s.fees + s.earned ∧
    t.earned > s.earned ∧ t.earned - s.earned = c.gross - c.fee := by
  have lt := (first_accepted h c p b yes).2.1
  simp only [booked]
  omega

open Readback.Receipt

structure Frozen where
  original : Candidate
  balance : Balance
  links : History

def annotate (s : Frozen) (n : Nat) (e : Entry Nat) :=
  {s with links := extend s.links n e}

def applyNotes (s : Frozen) (events : List (Nat × Entry Nat)) :=
  events.foldl (fun a p => annotate a p.1 p.2) s

theorem unchanged (s : Frozen) (events : List (Nat × Entry Nat)) :
    let t := applyNotes s events
    t.original = s.original ∧ t.balance = s.balance ∧ Retains s.links t.links := by
  induction events generalizing s with
  | nil => exact ⟨rfl,rfl,fun _ _ e => e⟩
  | cons p tail ih =>
    obtain ⟨orig,bal,keeps⟩ := ih (annotate s p.1 p.2)
    exact ⟨orig,bal,fun k e old => keeps k e (append_retains _ p.1 p.2 k e old)⟩

theorem no_repricing (s : Frozen) (events : List (Nat × Entry Nat)) (k : Nat)
    (w : Expected) (e : Entry Nat) (old : s.links k = some e)
    (bound : ∀ p, e.parent = some p → ∃ prior, s.links p = some prior) :
    observe (applyNotes s events).links k w = observe s.links k w :=
  original_stable _ _ k w e (unchanged s events).2.2 old bound

end Credit
