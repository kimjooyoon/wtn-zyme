import Restore

namespace RewardResume

open Book Rewards RewardFlow

def log (c : Capture) := c.trace.attempts.map Adaptive.Entry.event

def resume (c : Capture) (data : Row) :=
  restore c.source (log c) c.ids data

theorem captured {c : Capture} (ok : c.checked = true) : log c = c.issued := by
  have trace := (of_decide_eq_true ok).2.2.2.2.2.1
  have len := row_count {} c.issued
  unfold Capture.issued at len
  rw [RewardFlow.projected] at len
  unfold log
  rw [trace]
  exact (exact_entries 0 c.issued c.receipts len).1

theorem resume_iff {c : Capture} (ok : c.checked = true) (base : transfers c.pre = [])
    (data : Row) (s : Journal) :
    resume c data = some s ↔ data = pack c.source c.ids ∧ s = c.final := by
  have ids := (of_decide_eq_true ok).2.2.2.2.1
  unfold resume
  rw [captured ok,ids]
  unfold Capture.issued Capture.posts Capture.final Capture.before
  rw [exact_restore c.source c.pre c.attempts base]
  split <;> rename_i h
  · simp [h,eq_comm]
  · simp [h]

theorem continued {c : Capture} (ok : c.checked = true) (base : transfers c.pre = [])
    {s : Journal} {data : Row} (accepted : resume c data = some s) (next : List Evidence) :
    s = c.final ∧
    c.status ++ codes s next = codes c.before (c.attempts ++ next) ∧
    c.posts ++ selected s next = selected c.before (c.attempts ++ next) ∧
    replay s next = replay c.before (c.attempts ++ next) := by
  have join (start : Journal) (es : List Evidence) :
      codes start es ++ codes (replay start es) next = codes start (es ++ next) ∧
      selected start es ++ selected (replay start es) next = selected start (es ++ next) := by
    induction es generalizing start with
    | nil => exact ⟨rfl,rfl⟩
    | cons e es ih =>
      obtain ⟨a,b⟩ := ih (record start e)
      simp only [replay,List.foldl_cons,List.cons_append,codes,selected] at a b ⊢
      split <;> simp [a,b]
  have eq := ((resume_iff ok base data s).mp accepted).2
  rw [eq,(of_decide_eq_true ok).2.2.2.1]
  have part := join c.before c.attempts
  exact ⟨rfl,part.1,part.2,by simp [Capture.final,replay,List.foldl_append]⟩

theorem never_again {c : Capture} (ok : c.checked = true) (base : transfers c.pre = [])
    {s : Journal} {data : Row} (accepted : resume c data = some s) (next : List Evidence)
    (retry : Evidence) (seen : retry.p.key ∈ c.ids) :
    let t := replay s next
    verdict t retry ≠ 0 ∧ record t retry = t ∧ assets t.book = assets c.before.book := by
  have found : retry.p.key ∈ s.keys := by
    rw [(authenticated accepted).2.1]
    exact List.mem_reverse.mpr seen
  have old := retained s next _ found
  have no : verdict (replay s next) retry ≠ 0 := fun h => ((valid _ _).mp h).2.1 old
  refine ⟨no,rejection no,?_⟩
  rw [(continued ok base accepted next).2.2.2]
  exact funext (preserved c.before _)

def forgotten (s : Journal) : Journal := {s with history := []}

theorem lost_history (s : Journal) (e : Evidence) (seen : e.p.key ∈ s.keys)
    (consistent : verdict (forgotten s) e = 0) :
    record s e = s ∧
    (s.book.balance e.p.recipient).total <
      ((record (forgotten s) e).book.balance e.p.recipient).total ∧
    ((record (forgotten s) e).book.balance e.p.payer).total + e.p.gross =
      (s.book.balance e.p.payer).total := by
  have bad : verdict s e ≠ 0 := fun h => ((valid _ _).mp h).2.1 seen
  have pos := (of_decide_eq_true ((valid _ _).mp consistent).2.2.2.2.1).2.1
  obtain ⟨debit,credit,_⟩ := amounts consistent
  refine ⟨rejection bad,?_,debit⟩
  rw [credit]
  exact Nat.lt_add_of_pos_right (Nat.pos_of_ne_zero pos)

def trial (c : Capture) (data : Row) (duplicate : Evidence) (next : List Evidence)
    (before after erased status : Row) : Bool :=
  match resume c data with
  | none => false
  | some s =>
    decide (transfers c.pre = [] ∧ duplicate.p.key ∈ s.keys ∧
      verdict (forgotten s) duplicate = 0 ∧ verdict s duplicate = 2 ∧
      snapshot s = before ∧ snapshot (record (forgotten s) duplicate) = erased ∧
      snapshot (replay s next) = after ∧ codes s next = status)

end RewardResume
