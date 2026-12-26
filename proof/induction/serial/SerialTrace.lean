import SerialWire

namespace Handles.Serial

inductive Reply where
  | binary (raw : Octets.Bytes)
  | page (key : Option Nat)
  deriving DecidableEq

def Reply.key : Reply → Option Nat
  | .binary raw => unpack raw
  | .page key => key

def expected (n : Nat) (k : Kind) : Reply :=
  if k = .plain then .binary (allocate n)
  else .page (if n < lastId then some (n+1) else none)

abbrev View := List Nat × List Nat

structure Row where
  kind : Kind
  reply : Reply
  seen : Option View
  deriving DecidableEq

def Row.op (r : Row) := change (some r.kind)

def state (s : Store Kind) (xs : List Row) := run s (xs.map Row.op)

def view (s : Store Kind) : View := (ids s (fun _ => true),ids s program)

def ready (n : Nat) (xs : List Row) := filled n (xs.map Row.op)

def agrees (n : Nat) (xs : List Row) (r : Row) :=
  let s := seeded n
  let t := xs ++ [r]
  decide (r.reply = expected (state s xs).serial r.kind ∧
    r.seen = if ready n t then some (view (state s t)) else none)

def verifyFrom (n : Nat) (xs : List Row) : List Row → Bool
  | [] => true
  | r::rs => agrees n xs r && verifyFrom n (xs ++ [r]) rs

structure Trial where
  base : Nat
  rows : List Row

def Trial.checked (t : Trial) :=
  decide (t.base ≤ lastId) && ready t.base t.rows && verifyFrom t.base [] t.rows

theorem same_serial {s : Store Kind} (ok : Valid s) (xs : List Row) :
    (state s xs).serial = (state (seeded s.serial) xs).serial := by
  rw [state,state,serial ok,serial (seeded_valid ok.1)]
  rfl

theorem at_row {n : Nat} {r : Row} {xs ys : List Row} (zs : List Row)
    (h : verifyFrom n zs (xs ++ r::ys) = true) : agrees n (zs ++ xs) r = true := by
  induction xs generalizing zs with
  | nil =>
    rw [List.append_nil]
    exact (Bool.and_eq_true_iff.mp h).1
  | cons x xs ih =>
    have next := ih (zs ++ [x]) (Bool.and_eq_true_iff.mp h).2
    simpa only [List.append_assoc,List.singleton_append] using next

theorem checked_at {t : Trial} {s : Store Kind} (ok : Valid s) (same : s.serial = t.base)
    (cert : t.checked = true) {xs ys : List Row} {r : Row} (split : t.rows = xs ++ r::ys) :
    r.reply = expected (state s xs).serial r.kind ∧
    r.seen = (if ready t.base (xs ++ [r]) then some (view (state s (xs ++ [r]))) else none) := by
  have all := (Bool.and_eq_true_iff.mp cert).2
  rw [split] at all
  have h := at_row [] all
  simp only [List.nil_append,agrees,decide_eq_true_eq] at h
  rw [← same] at h ⊢
  refine ⟨h.1.trans ?_,?_⟩
  · rw [← same_serial ok]
  · by_cases full : ready s.serial (xs ++ [r]) = true
    · have eq : state s (xs ++ [r]) = state (seeded s.serial) (xs ++ [r]) := seeded_run ok full
      rw [eq]
      exact h.2
    · rw [ite_eq_right full]
      rw [ite_eq_right full] at h
      exact h.2

def Published (s : Store Kind) (r : Row) :=
  let next := step s r.op
  s.serial < lastId ∧ r.reply.key = some next.serial ∧ next.serial = s.serial + 1 ∧
    record next next.serial = some (next.serial,r.kind)

def Rejected (s : Store Kind) (r : Row) :=
  s.serial = lastId ∧ r.reply.key = none ∧
    (∀ raw, r.reply = .binary raw → Octets.unpackFault raw = some (4,0)) ∧
    ∀ tail, run s (r.op :: tail) = s

theorem transition {s : Store Kind} (ok : Valid s) {r : Row}
    (issued : r.reply = expected s.serial r.kind) : Published s r ∨ Rejected s r := by
  by_cases room : s.serial < lastId
  · left
    let item := (decide (r.kind = .lookup),r.kind)
    have stored := lifetime ok room item []
    simp only [accepted,List.filterMap_nil,List.take_nil,age,ite_eq_left (positive item.1)] at stored
    have id : (step s r.op).serial = s.serial + 1 := by
      change (step s (some item)).serial = _
      rw [step,ite_eq_left room]
      rfl
    refine ⟨room,?_,id,?_⟩
    · rw [id,issued,expected]
      split
      · rw [Reply.key,allocate,ite_eq_left room,roundtrip room]
      · rfl
    · rw [id]
      exact stored
  · right
    have stop := Nat.le_antisymm ok.1 (Nat.le_of_not_lt room)
    have deny := exhausted stop []
    refine ⟨stop,?_,?_,fun _ => saturated (Nat.le_of_eq stop.symm) _⟩
    · rw [issued,expected]
      split
      · exact deny.2.1
      · rfl
    · intro raw equal
      rw [issued,expected] at equal
      split at equal
      · cases equal
        exact deny.1
      · contradiction

theorem reported {t : Trial} {s : Store Kind} (ok : Valid s) (same : s.serial = t.base)
    (cert : t.checked = true) {xs ys : List Row} {r : Row} (split : t.rows = xs ++ r::ys)
    {v : View} (seen : r.seen = some v) :
    let after := state s (xs ++ [r])
    Valid after ∧ Unique after ∧
    ∀ id, (id ∈ v.1 ↔ ∃ k, record after id = some (id,k)) ∧
      (id ∈ v.2 ↔ ∃ k, record after id = some (id,k) ∧ program k = true) := by
  have h := (checked_at ok same cert split).2
  rw [seen,← same] at h
  split at h
  · rename_i full
    have eq : state s (xs ++ [r]) = state (seeded s.serial) (xs ++ [r]) := seeded_run ok full
    have distinct : Unique (state s (xs ++ [r])) := by
      rw [eq]
      exact unique_run (seeded_valid ok.1) (by simp [Unique,entries,seeded]) _
    refine ⟨run_valid ok _,distinct,?_⟩
    rw [Option.some.inj h]
    intro id
    exact ⟨by simpa [view] using ids_iff distinct id (fun _ => true),ids_iff distinct id program⟩
  · contradiction

def Verified (t : Trial) :=
  t.base ≤ lastId ∧
  ∀ s, Valid s → s.serial = t.base →
    state s t.rows = state (seeded t.base) t.rows ∧
    ∀ xs ys r, t.rows = xs ++ r::ys →
      (Published (state s xs) r ∨ Rejected (state s xs) r) ∧
      ∀ v, r.seen = some v →
        let after := state s (xs ++ [r])
        Valid after ∧ Unique after ∧
        ∀ id, (id ∈ v.1 ↔ ∃ k, record after id = some (id,k)) ∧
          (id ∈ v.2 ↔ ∃ k, record after id = some (id,k) ∧ program k = true)

theorem verified {t : Trial} (cert : t.checked = true) : Verified t := by
  obtain ⟨bound,full⟩ := Bool.and_eq_true_iff.mp (Bool.and_eq_true_iff.mp cert).1
  refine ⟨of_decide_eq_true bound,?_⟩
  intro s ok same
  constructor
  · rw [← same] at full ⊢
    exact seeded_run ok full
  · intro xs ys r split
    exact ⟨transition (run_valid ok _) (checked_at ok same cert split).1,
      fun _ seen => reported ok same cert split seen⟩

end Handles.Serial
