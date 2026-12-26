import Circuit

namespace RewardRestart

open RewardRead

structure Pair where
  questions : Nat
  payments : Nat
  deriving DecidableEq

structure Stamp where
  files : Pair
  versions : Pair
  deriving DecidableEq

structure Window where
  origin : Pair
  start : Stamp
  used : Stamp
  finish : Stamp

def first (a b : Pair) : Nat :=
  if a.questions ≠ b.questions then 1 else if a.payments ≠ b.payments then 2 else 0

def guardAt (n : Nat) (a b : Pair) (next : Nat) :=
  if a = b then next else n + first a b

def cut (w : Window) : Nat :=
  guardAt 0 w.origin w.start.files <|
  guardAt 2 w.origin w.used.files <|
  guardAt 4 w.origin w.finish.files <|
  guardAt 6 w.start.versions w.used.versions <|
  guardAt 8 w.used.versions w.finish.versions 0

def anchored (w : Window) :=
  w.start.files = w.origin ∧ w.used.files = w.origin ∧ w.finish.files = w.origin ∧
  w.start.versions = w.used.versions ∧ w.used.versions = w.finish.versions

def endpoints (w : Window) :=
  decide (w.start.files = w.origin ∧ w.start = w.finish)

def read (p : Zyme.Packet) (f : Facts) (n : UInt64) (w : Window) : Zyme.Result :=
  if cut w = 0 then Zyme.invoke p (input f n) else none

theorem first_zero (a b : Pair) : first a b = 0 ↔ a = b := by
  cases a
  cases b
  simp [first]
  grind

theorem guard_zero (n : Nat) (a b : Pair) (next : Nat) :
    guardAt n a b next = 0 ↔ b = a ∧ next = 0 := by
  by_cases same : a = b
  · simp [guardAt,same]
  · simp [guardAt,same,first_zero,Ne.symm same]

theorem exact_cut (w : Window) : cut w = 0 ↔ anchored w := by
  simp only [cut,guard_zero,anchored,and_true]
  grind

theorem published {p : Zyme.Packet} (ok : Faithful p) (f : Facts) (n : UInt64) (w : Window) :
    read p f n w = typed (output f n) ↔ anchored w := by
  rw [read,(ok.2 f n).2.1,← exact_cut]
  split <;> simp_all [typed]

theorem rejected (p : Zyme.Packet) (f : Facts) (n : UInt64) {w : Window}
    (bad : ¬ anchored w) : read p f n w = none := by
  simp [read,exact_cut,bad]

theorem receipt {p : Zyme.Packet} (ok : Faithful p) (f : Facts) (n : UInt64) (w : Window) :
    read p f n w = typed [6,n,charge n,net n] ↔
    anchored w ∧ f.published ∧ f.own ∧ f.exists_ ∧ f.given ∧ f.payer ∧
    f.recipient ∧ f.distinct ∧ f.same ∧ Book.fee n.toNat < n.toNat := by
  rw [read,← disclose ok f n,← exact_cut]
  split
  · simp [*]
  · simp [*,typed]

theorem steady (s : Stamp) : anchored ⟨s.files,s,s,s⟩ := ⟨rfl,rfl,rfl,rfl,rfl⟩

theorem no_content_test (a b : Pair) (changed : a ≠ b) (v : Pair) :
    ¬ ∃ test : Pair → Bool, ∀ f : Pair, test v = true ↔ anchored
      ⟨a,⟨f,v⟩,⟨f,v⟩,⟨f,v⟩⟩ := by
  rintro ⟨test,h⟩
  have ok := (h a).mpr (steady ⟨a,v⟩)
  exact changed ((h b).mp ok).1.symm

theorem temporary_swap (s x : Stamp) (changed : s.files ≠ x.files) :
    let w : Window := ⟨s.files,s,x,s⟩
    endpoints w = true ∧ cut w = 2 + first s.files x.files ∧ ¬ anchored w := by
  exact ⟨by simp [endpoints],by simp [cut,guardAt,changed],fun h => changed h.2.1.symm⟩

theorem revised (s t : Stamp) (same : s.files = t.files) :
    anchored ⟨s.files,t,t,t⟩ := by rw [same]; exact steady t

theorem stale_inside (s t : Stamp) (changed : s.versions ≠ t.versions)
    (same : s.files = t.files) :
    cut ⟨s.files,s,t,t⟩ = 6 + first s.versions t.versions ∧
    cut ⟨s.files,s,s,t⟩ = 8 + first s.versions t.versions := by
  simp [cut,guardAt,same,changed]

end RewardRestart
