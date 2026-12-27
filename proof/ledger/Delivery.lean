import Std

namespace Delivery

inductive Cell where
  | literal (value : Nat)
  | ref (atIndex : Nat)
  | withheld
  | failed
  | encoded

def visible : Cell → Option Nat
  | .literal x => some x
  | _ => none

def resolve (before : List Cell) : Cell → Option Nat
  | .ref i => before[i]?.bind visible
  | c => visible c

theorem reference (before : List Cell) (i x : Nat) :
    resolve before (.ref i) = some x ↔ before[i]? = some (.literal x) := by
  simp only [resolve]
  cases before[i]? with
  | none => simp
  | some c => cases c <;> simp [visible]

theorem earlier {before : List Cell} {i x : Nat} (ok : resolve before (.ref i) = some x) :
    i < before.length := by
  by_cases later : i < before.length
  · exact later
  have h := (reference before i x).mp ok
  rw [List.getElem?_eq_none (Nat.le_of_not_gt later)] at h
  contradiction

theorem reset (i : Nat) : resolve [] (.ref i) = none := by simp [resolve]

theorem withheld {before : List Cell} {i : Nat} (h : before[i]? = some .withheld) :
    resolve before (.ref i) = none := by simp [resolve, h, visible]

theorem indirect {before : List Cell} {i j : Nat} (h : before[i]? = some (.ref j)) :
    resolve before (.ref i) = none := by simp [resolve, h, visible]

def checked (before : List Cell) : List Nat → List Cell → Prop
  | [], [] => True
  | key :: keys, c :: cells => resolve before c = some key ∧ checked (before ++ [c]) keys cells
  | _, _ => False

theorem aligned {keys : List Nat} {cells before : List Cell} (ok : checked before keys cells) :
    keys.length = cells.length := by
  induction keys generalizing before cells with
  | nil => cases cells <;> simp_all [checked]
  | cons key keys ih =>
    cases cells with
    | nil => contradiction
    | cons c cells =>
      simp only [checked] at ok
      exact congrArg Nat.succ (ih ok.2)

theorem distinct {x y : Nat} {rest : List Nat} {cells : List Cell} (ne : x ≠ y) :
    ¬checked [] (x :: y :: rest) (.literal x :: .ref 0 :: cells) := by
  simp [checked, resolve, visible, ne]

theorem gains {base trial : Nat} (positive : base > 0)
    (accept : trial * 100 ≤ base * 97) : trial < base := by omega

theorem overhead {base trial : Nat}
    (accept : trial * 100 ≤ base * 103) : trial ≤ base + (base * 3) / 100 := by omega

def decode (before : List Cell) : List Cell → List (Option Nat)
  | [] => []
  | c :: cells => resolve before c :: decode (before ++ [c]) cells

theorem literals {keys : List Nat} {cells before : List Cell} (ok : checked before keys cells) :
    decode before cells = keys.map some := by
  induction keys generalizing before cells with
  | nil => cases cells <;> simp_all [checked, decode]
  | cons key keys ih =>
    cases cells with
    | nil => contradiction
    | cons c cells =>
      simp only [checked] at ok
      simp [decode, ok.1, ih ok.2]

inductive Pages : List Nat → List (List Cell) → Prop where
  | done : Pages [] []
  | step {keys cells pages} (positive : 0 < cells.length)
      (accepted : checked [] (keys.take cells.length) cells)
      (rest : Pages (keys.drop cells.length) pages) :
      Pages keys (cells :: pages)

theorem advances {keys : List Nat} {cells : List Cell}
    (positive : 0 < cells.length) (ok : checked [] (keys.take cells.length) cells) :
    cells.length ≤ keys.length ∧ (keys.drop cells.length).length < keys.length := by
  have h := aligned ok
  rw [List.length_take] at h
  rw [List.length_drop]
  omega

theorem ordered {keys pages} (ok : Pages keys pages) :
    pages.flatMap (decode []) = keys.map some := by
  induction ok with
  | done => rfl
  | @step keys cells pages _ accepted _ ih =>
    rw [List.flatMap_cons, literals accepted, ih, ← List.map_append, List.take_append_drop]

theorem bounded {keys pages} (ok : Pages keys pages) : pages.length ≤ keys.length := by
  induction ok with
  | done => exact Nat.le_refl 0
  | step pos accepted _ ih =>
    have h := (advances pos accepted).2
    rw [List.length_cons]
    omega

theorem empty_page {keys pages} : ¬ Pages keys ([] :: pages) := by
  intro h
  cases h with
  | step pos _ _ => exact Nat.lt_irrefl 0 pos

theorem no_cross_page {keys pages i cells} : ¬ Pages keys ((.ref i :: cells) :: pages) := by
  intro h
  cases h with
  | step _ accepted _ =>
    cases keys <;> simp [checked, reset] at accepted

def route (first second : Nat) : Nat := if first = 0 ∧ second = 0 then 3 else 1

theorem two_passes {first second} : route first second = 3 ↔ first = 0 ∧ second = 0 := by
  simp [route]

namespace Inputs

abbrev Key := Nat × Nat

inductive Input where
  | missing
  | paid (origin required : Nat) (prior : Option Nat) (grant : Bool)

inductive Action where
  | accept
  | pending
  | probe (key : Key)

def plan : Input → Action
  | .missing => .pending
  | .paid origin required prior grant =>
    if prior = some required then .accept
    else if grant then .probe (origin, required) else .pending

def passes (result : Key → Option Bool) : Action → Prop
  | .accept => True
  | .pending => False
  | .probe key => result key = some true

def usable (result : Key → Option Bool) : Input → Prop
  | .missing => False
  | .paid origin required prior grant =>
    prior = some required ∨ (grant = true ∧ result (origin, required) = some true)

theorem exact_input (result : Key → Option Bool) (x : Input) :
    passes result (plan x) ↔ usable result x := by
  cases x with
  | missing => simp [passes, plan, usable]
  | paid o r p g =>
    by_cases h : p = some r <;> cases g <;> simp [passes, plan, usable, h]

theorem no_inherited_grant {o r p} (other : p ≠ some r) (result : Key → Option Bool) :
    ¬ passes result (plan (.paid o r p false)) := by
  simp [exact_input, usable, other]

def unique : List Key → List Key
  | [] => []
  | k :: ks => k :: (unique ks).filter (· != k)

theorem included (k : Key) (ks : List Key) : k ∈ unique ks ↔ k ∈ ks := by
  induction ks with
  | nil => simp [unique]
  | cons a as ih =>
    by_cases h : k = a <;> simp [unique, ih, h]

theorem once (ks : List Key) : (unique ks).Nodup := by
  induction ks with
  | nil => simp [unique]
  | cons k ks ih =>
    rw [unique, List.nodup_cons]
    exact ⟨by simp, ih.sublist (List.filter_sublist)⟩

def requests (xs : List Input) := xs.filterMap fun x =>
  match plan x with
  | .probe k => some k
  | _ => none

theorem minimum_reads (xs : List Input) (other : List Key)
    (covers : requests xs ⊆ other) : (unique (requests xs)).length ≤ other.length := by
  exact (once _).length_le_of_subset fun k hk => covers ((included k _).mp hk)

def ready (xs : List Input) (result : Key → Option Bool) :=
  (∀ x ∈ xs, plan x ≠ .pending) ∧ ∀ k ∈ unique (requests xs), result k = some true

theorem decision (xs : List Input) (result : Key → Option Bool) :
    ready xs result ↔ ∀ x ∈ xs, usable result x := by
  constructor
  · rintro ⟨allowed, ok⟩ x hx
    rw [← exact_input]
    cases h : plan x with
    | accept => trivial
    | pending => exact False.elim (allowed x hx h)
    | probe k =>
      apply ok
      rw [included, requests, List.mem_filterMap]
      exact ⟨x, hx, by simp [h]⟩
  · intro valid
    have checked := fun x hx => (exact_input result x).mpr (valid x hx)
    constructor
    · intro x hx h
      have ha := checked x hx
      rw [h] at ha
      exact ha
    · intro k hk
      rw [included, requests, List.mem_filterMap] at hk
      obtain ⟨x, hx, key⟩ := hk
      have ha := checked x hx
      cases h : plan x <;> simp_all [passes]

theorem run_equivalent (o r : Nat) (prior : Option Nat) (grant : Bool) (rest : List Bool)
    (result : Key → Option Bool) :
    ready ((grant :: rest).map (Input.paid o r prior)) result ↔
      passes result (plan (.paid o r prior ((grant :: rest).all id))) := by
  rw [decision, exact_input]
  by_cases h : prior = some r
  · constructor
    · exact fun _ => Or.inl h
    · intro _ x hx
      obtain ⟨_,_,rfl⟩ := List.mem_map.mp hx
      exact Or.inl h
  · simp only [List.mem_map]
    constructor
    · intro valid
      have each : ∀ g ∈ grant :: rest, g = true ∧ result (o,r) = some true := by
        intro g hg
        simpa [usable, h] using valid _ ⟨g,hg,rfl⟩
      exact Or.inr ⟨List.all_eq_true.mpr (fun g hg => (each g hg).1), (each grant (by simp)).2⟩
    · intro ok x hx
      obtain ⟨g,hg,rfl⟩ := hx
      have both := Or.resolve_left ok h
      exact Or.inr ⟨List.all_eq_true.mp both.1 g hg, both.2⟩

end Inputs

end Delivery
