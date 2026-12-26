import Streaming

namespace Book.Matched

open Streaming

def projected (s : Store) := replay {} s.log

theorem aligned (s : Store) : Aligned s.snapshot (projected s) :=
  replay_aligned ⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩ s.log

def admit (a : Authority) (s : Store) (rev es : List Event) : Prop :=
  rev = s.log ∧ es ≠ [] ∧ es.length ≤ limit ∧ es.length ≤ s.writes ∧
  debit es ≤ s.balance ∧ (∀ e ∈ es, ScopeOK a e) ∧
  failed ∉ compactRun (projected s) es

instance (a : Authority) (s : Store) (rev es : List Event) : Decidable (admit a s rev es) := by
  unfold admit
  infer_instance

theorem decision (a : Authority) (s : Store) (rev es : List Event) :
    admit a s rev es ↔ Ready a s rev es := by
  unfold admit Ready
  rw [retirement_sound (aligned s)]

def append (a : Authority) (s : Store) (rev es : List Event) : Store × Bool :=
  if s.log.length + es.length ≤ limit ∧ admit a s rev es then
    (⟨s.log ++ es, s.balance - debit es, s.writes - es.length⟩, true)
  else (s, false)

theorem equivalent {a : Authority} {s : Store} {rev es : List Event}
    (fit : s.log.length + es.length ≤ limit) :
    append a s rev es = submit a s rev es := by
  simp [append, submit, fit, decision]

theorem atomic {a : Authority} {s : Store} {rev es : List Event}
    (bad : failed ∈ (run s.snapshot es).2) :
    append a s rev es = (s, false) := by
  by_cases fit : s.log.length + es.length ≤ limit
  · rw [equivalent fit]
    exact invalid_batch bad
  · simp [append, fit]

theorem once {a : Authority} {s : Store} {rev es : List Event}
    (ok : (append a s rev es).2 = true) (other : Authority) (more : List Event) :
    let t := (append a s rev es).1
    t.log = s.log ++ es ∧ t.balance + debit es = s.balance ∧
    t.writes + es.length = s.writes ∧ append other t rev more = (t, false) := by
  by_cases fit : s.log.length + es.length ≤ limit
  · rw [equivalent fit] at ok ⊢
    obtain ⟨_, log, stale, _, cost, writes, _, _⟩ := committed ok
    refine ⟨log, cost, writes, ?_⟩
    have reject : ¬ admit other (submit a s rev es).1 rev more := fun h => stale h.1.symm
    simp [append, reject]
  · simp [append, fit] at ok

def fields (p : Coins) : Nat × Option Nat :=
  (p.total, if p.free = 0 then none else some p.earned)

def restore (f : Nat × Option Nat) : Coins :=
  ⟨f.1 - f.2.getD f.1, f.2.getD f.1⟩

theorem lossless (p : Coins) : restore (fields p) = p := by
  cases p with
  | mk f e =>
    by_cases h : f = 0 <;> simp [restore, fields, Coins.total, h]

abbrev Slots (α : Type) := Fin 64 → Option (Nat × α)
def lane (id : Nat) : Fin 64 := ⟨id % 64, Nat.mod_lt _ (by decide)⟩

variable {α : Type} (render : Nat → α) (small : α → Bool)

def replaceAt (cache : Slots α) (i : Fin 64) (value : Option (Nat × α)) : Slots α :=
  fun j => if j = i then value else cache j

def sound (cache : Slots α) :=
  ∀ i tag row, cache i = some (tag, row) → row = render tag

def cached (cache : Slots α) : List Nat → List α
  | [] => []
  | id :: ids =>
    match cache (lane id) with
    | some (tag, row) => if tag = id then row :: cached cache ids else
        let v := render id
        v :: cached (if small v then replaceAt cache (lane id) (some (id, v)) else cache) ids
    | none =>
        let v := render id
        v :: cached (if small v then replaceAt cache (lane id) (some (id, v)) else cache) ids

theorem hit_miss (cache : Slots α) (ids : List Nat) (h : sound render cache) :
    cached render small cache ids = ids.map render := by
  induction ids generalizing cache with
  | nil => rfl
  | cons id ids ih =>
    have next : sound render (if small (render id) then
        replaceAt cache (lane id) (some (id, render id)) else cache) := by
      split
      · intro i tag row eq
        by_cases hit : i = lane id
        · subst i
          simp [replaceAt] at eq
          obtain ⟨rfl, rfl⟩ := eq
          rfl
        · exact h i tag row (by simpa [replaceAt, hit] using eq)
      · exact h
    rw [cached, List.map_cons]
    split
    · rename_i tag row eq
      split
      · rename_i hit
        rw [h _ _ _ eq, hit, ih cache h]
      · exact congrArg (List.cons (render id)) (ih _ next)
    · exact congrArg (List.cons (render id)) (ih _ next)

theorem snapshot (s : Store) (ids : List Nat) (keep : Nat × Option Nat → Bool) :
    cached (fun i => fields ((projected s).balance i)) keep (fun _ => none) ids =
    ids.map (fun i => fields (s.snapshot.balance i)) := by
  rw [hit_miss _ _ _ _ (by intro _ _ _ h; cases h)]
  simp only [(aligned s).balances]

theorem page_fits {base page factor : Nat} (hp : 0 < page) (hf : 0 < factor) :
    factor ≤ base / page ↔ page ≤ base / factor := by
  rw [Nat.le_div_iff_mul_le hp, Nat.le_div_iff_mul_le hf, Nat.mul_comm factor page]

theorem rss_floor {base page factor resident : Nat} (hp : 0 < page)
    (measured : page ≤ resident) (bound : base / page < factor) :
    base < resident * factor := by
  have lt := (Nat.div_lt_iff_lt_mul hp).mp bound
  rw [Nat.mul_comm factor page] at lt
  exact Nat.lt_of_lt_of_le lt (Nat.mul_le_mul_right factor measured)

def targets (es : List Event) := es.filterMap fun e =>
  match e.op with
  | 2 | 3 => some e.who
  | 7 => some e.arg
  | _ => none

def funded (s : Store) (es : List Event) := (targets es).all fun id =>
  let p := (projected s).balance id
  decide (p.free ≠ 0 ∨ p.earned ≠ 0)

def namesOK (s : Store) (es : List Event) (judge similar : Nat → Bool) :=
  (targets es).all fun id =>
    judge id || decide (0 < (s.snapshot.balance id).total) || !similar id

theorem funded_known {s : Store} {es : List Event}
    (fast : funded s es = true) (judge similar : Nat → Bool) :
    namesOK s es judge similar = true := by
  apply List.all_eq_true.mpr
  intro id mem
  have pos := List.all_eq_true.mp fast id mem
  simp only [decide_eq_true_eq] at pos
  rw [(aligned s).balances id]
  have enough : 0 < ((projected s).balance id).total := by
    unfold Coins.total
    omega
  simp [enough]

theorem named_append (s : Store) (a : Authority) (rev es : List Event)
    (judge similar : Nat → Bool) (fit : s.log.length + es.length ≤ limit) :
    (if funded s es || namesOK s es judge similar then append a s rev es else (s,false)) =
    (if namesOK s es judge similar then submit a s rev es else (s,false)) := by
  rw [equivalent fit]
  by_cases fast : funded s es = true
  · simp [fast, funded_known fast judge similar]
  · simp [fast]

end Book.Matched
