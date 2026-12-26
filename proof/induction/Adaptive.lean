import Frame
import Commit

namespace Adaptive

open Book

abbrev Engine (D : Type) := D → Event → D × Row
abbrev Program (U I : Type) := U → Row → I → Option (Event × U)

structure Control (U : Type) where
  user : U
  last : Row := []
  index : Nat := 0
  deriving DecidableEq

structure Entry where
  index : Nat
  event : Event
  receipt : Row
  deriving DecidableEq

structure Result (D U : Type) where
  ledger : D
  control : Control U
  log : List Entry

variable {D U I : Type}

def Control.skip (c : Control U) := {c with index := c.index + 1}

def Control.receive (c : Control U) (next : U) (row : Row) : Control U :=
  ⟨if row.head? = some 0 then c.user else next, row, c.index + 1⟩

def execute (engine : Engine D) (p : Program U I) (d : D) (c : Control U) :
    List I → Result D U
  | [] => ⟨d,c,[]⟩
  | i :: rest =>
    match p c.user c.last i with
    | none => execute engine p d c.skip rest
    | some (e,next) =>
      let r := engine d e
      let tail := execute engine p r.1 (c.receive next r.2) rest
      {tail with log := ⟨c.index,e,r.2⟩ :: tail.log}

theorem append (engine : Engine D) (p : Program U I) (d : D) (c : Control U) (xs ys : List I) :
    let a := execute engine p d c xs
    let b := execute engine p a.ledger a.control ys
    execute engine p d c (xs ++ ys) = {b with log := a.log ++ b.log} := by
  induction xs generalizing d c with
  | nil => rfl
  | cons i xs ih =>
    simp only [List.cons_append, execute]
    split
    · exact ih _ _
    · rw [ih]; rfl

theorem counts (engine : Engine D) (p : Program U I) (d : D) (c : Control U) (xs : List I) :
    let t := execute engine p d c xs
    t.control.index = c.index + xs.length ∧ t.log.length ≤ xs.length := by
  induction xs generalizing d c with
  | nil => simp [execute]
  | cons i xs ih =>
    simp only [execute]
    split
    · have h := ih d c.skip
      simp only [Control.skip, List.length_cons] at h ⊢
      omega
    · rename_i e u _
      have h := ih (engine d e).1 (c.receive u (engine d e).2)
      simp only [Control.receive, List.length_cons] at h ⊢
      omega

variable {p : Program U I} {s : State} {c : Control U} {i : I} {e : Event} {next : U}

theorem skip (rest : List I) (h : p c.user c.last i = none) :
    execute step p s c (i :: rest) = execute step p s c.skip rest := by
  rw [execute, h]

theorem rollback (rest : List I) (h : p c.user c.last i = some (e,next))
    (bad : (step s e).2 = failed) :
    let tail := execute step p s ⟨c.user,failed,c.index+1⟩ rest
    execute step p s c (i :: rest) = {tail with log := ⟨c.index,e,failed⟩ :: tail.log} := by
  have unchanged : (step s e).1 = s := failure_atomic bad
  rw [execute, h]
  simp only [unchanged, bad]
  rfl

theorem advance (rest : List I) (h : p c.user c.last i = some (e,next))
    (ok : allowed s e = true) :
    let row := success (after s e) e
    let tail := execute step p (after s e) ⟨next,row,c.index+1⟩ rest
    execute step p s c (i :: rest) = {tail with log := ⟨c.index,e,row⟩ :: tail.log} := by
  rw [execute, h]
  simp only [(accepted ok).2]
  rfl

def events (xs : List Entry) := xs.map Entry.event
def receipts (xs : List Entry) := xs.map Entry.receipt

def Entry.keep (x : Entry) : Bool :=
  decide (2 ≤ x.event.op ∧ x.event.op ≤ 7 ∧ x.receipt.head? = some 1)

def writes (xs : List Entry) := events (xs.filter Entry.keep)
def written (xs : List Entry) := receipts (xs.filter Entry.keep)

theorem recorded (p : Program U I) (s : State) (c : Control U) (xs : List I) :
    let t := execute step p s c xs
    run s (events t.log) = (t.ledger, receipts t.log) := by
  induction xs generalizing s c with
  | nil => rfl
  | cons i xs ih =>
    simp only [execute]
    split
    · exact ih _ _
    · rename_i e u _
      simp only [events, receipts, List.map_cons, run_cons]
      have h := ih (after s e) (c.receive u (step s e).2)
      simp only [events, receipts, after] at h ⊢
      rw [h]

theorem discarded {idx : Nat} (h : Entry.keep ⟨idx,e,(step s e).2⟩ = false) :
    after s e = s := by
  by_cases ok : allowed s e = true
  · rw [(accepted ok).2] at h
    simp [Entry.keep, success] at h
    rw [(accepted ok).1]
    simp only [commit]
    split <;> first | rfl | omega
  · exact failure_atomic ((failed_iff s e).mpr (by simpa using ok))

theorem project (s t : State) (log : List Entry)
    (h : run s (events log) = (t, receipts log)) :
    run s (writes log) = (t, written log) := by
  induction log generalizing s with
  | nil => exact h
  | cons x xs ih =>
    simp only [events, receipts, List.map_cons, run_cons, Prod.mk.injEq, List.cons.injEq] at h
    have tail := ih (after s x.event) (Prod.ext h.1 h.2.2)
    cases keep : x.keep with
    | false =>
      have drop : after s x.event = s := discarded (idx := x.index) (by rw [h.2.1]; exact keep)
      rw [drop] at tail
      simpa [writes, written, keep] using tail
    | true =>
      simp only [writes, written, List.filter_cons, keep, ite_true, events, receipts,
        List.map_cons, run_cons, h.2.1]
      unfold writes written events receipts at tail
      rw [tail]

theorem replay (p : Program U I) (s : State) (c : Control U) (xs : List I) :
    let t := execute step p s c xs
    run s (writes t.log) = (t.ledger, written t.log) :=
  project _ _ _ (recorded p s c xs)

theorem clean (log : List Entry) : failed ∉ written log := by
  intro bad
  obtain ⟨x,hx,he⟩ := List.mem_map.mp bad
  have h := (List.mem_filter.mp hx).2
  simp [Entry.keep,he,failed,List.replicate_succ] at h

theorem write_ops {log : List Entry} {e : Event} (h : e ∈ writes log) :
    2 ≤ e.op ∧ e.op ≤ 7 := by
  obtain ⟨x,hx,rfl⟩ := List.mem_map.mp h
  have keep := (List.mem_filter.mp hx).2
  simp [Entry.keep] at keep
  exact ⟨keep.1,keep.2.1⟩

theorem bounded (p : Program U I) (s : State) (c : Control U) (xs : List I) :
    (writes (execute step p s c xs).log).length ≤ xs.length := by
  unfold writes events
  rw [List.length_map]
  exact Nat.le_trans (List.length_filter_le _ _) (counts step p s c xs).2

end Adaptive
