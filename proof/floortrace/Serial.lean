namespace FloorTrace

inductive Op
  | init | read | advance
  deriving DecidableEq

structure Request where
  op : Op
  target : Nat
  lost : Bool

abbrev Link := Nat → Nat → Bool
abbrev Rule := Nat → Request → Nat

def locked (linked : Link) (old : Nat) (r : Request) : Nat :=
  match r.op with
  | .init => if old = 0 then 5 else 2
  | .read => if old = 0 then 1 else if old = r.target then 6 else 3
  | .advance => if old = 0 then 1 else if linked old r.target then 7 else 4

def changes (c : Nat) : Bool := c == 5 || c == 7

def advance (old : Nat) (r : Request) (c : Nat) :=
  if changes c then r.target else old

inductive End
  | known (point : Nat)
  | unknown (prior target : Nat)
  | invalid

abbrev Result := List Nat × End

def emit (old : Nat) (r : Request) (c : Nat) (tail : Unit → Result) : Result :=
  if r.lost then
    if changes c then ([], .unknown old r.target) else ([], .invalid)
  else (c :: (tail ()).1, (tail ()).2)

def serial (link : Link) (old : Nat) : List Request → Result
  | [] => ([], .known old)
  | r :: rest =>
    let c := locked link old r
    emit old r c (fun _ => serial link (advance old r c) rest)

abbrev Memo := Option (Nat × Nat)

def valid (old : Nat) : Memo → Prop
  | none => True
  | some (target, c) => c = if old = 0 then 1 else if old = target then 6 else 3

def select (f : Rule) (old : Nat) (r : Request) (cache : Memo) :=
  match r.op, cache with
  | .read, some (target, c) => if target = r.target then c else f old r
  | _, _ => f old r

def remember (r : Request) (c : Nat) : Memo :=
  if r.op = .read then some (r.target, c) else none

def run (f : Rule) (old : Nat) (cache : Memo) : List Request → Result
  | [] => ([], .known old)
  | r :: rest =>
    let c := select f old r cache
    emit old r c (fun _ => run f (advance old r c) (remember r c) rest)

theorem hit {old : Nat} {cache : Memo} {f : Rule} {link : Link}
    (eq : ∀ s e, f s e = locked link s e) (ok : valid old cache) (r : Request) :
    select f old r cache = locked link old r := by
  rcases r with ⟨op, target, lost⟩
  cases op with
  | init | advance => exact eq _ _
  | read =>
    cases cache with
    | none => exact eq _ _
    | some item =>
      rcases item with ⟨k, c⟩
      simp only [select, eq]
      split
      · subst k
        exact ok
      · rfl

theorem unchanged (link : Link) (old target : Nat) (lost : Bool) :
    let r : Request := ⟨.read, target, lost⟩
    advance old r (locked link old r) = old := by
  simp only [advance, locked]
  split <;> first | rfl | (split <;> rfl)

theorem cache_preserved (link : Link) (old : Nat) (r : Request) :
    let c := locked link old r
    valid (advance old r c) (remember r c) := by
  rcases r with ⟨op, target, lost⟩
  cases op with
  | read =>
    dsimp only
    rw [unchanged]
    rfl
  | init | advance => exact True.intro

theorem equivalent {link : Link} {f : Rule}
    (eq : ∀ s e, f s e = locked link s e)
    (events : List Request) (old : Nat) (cache : Memo) (ok : valid old cache) :
    run f old cache events = serial link old events := by
  induction events generalizing old cache with
  | nil => rfl
  | cons r rest ih =>
    simp only [run, serial, hit eq ok, ih _ _ (cache_preserved link old r)]

theorem no_retry {link : Link} {f : Rule} (eq : ∀ s e, f s e = locked link s e)
    (old : Nat) (r : Request) (a b : List Request) (lost : r.lost = true) :
    run f old none (r :: a) = run f old none (r :: b) := by
  rw [equivalent eq _ old none True.intro, equivalent eq _ old none True.intro]
  simp only [serial, emit, lost, ite_true]

theorem lost_write (link : Link) (old : Nat) (r : Request) (rest : List Request)
    (lost : r.lost = true) (ok : changes (locked link old r) = true) :
    serial link old (r :: rest) = ([], .unknown old r.target) := by
  simp [serial, emit, lost, ok]

theorem read_after_write (link : Link) (old : Nat) (r : Request)
    (ok : changes (locked link old r) = true) (ack : r.lost = false) (nz : r.target ≠ 0) :
    serial link old [r, ⟨.read, r.target, false⟩] =
      ([locked link old r, 6], .known r.target) := by
  simp only [serial, emit, ack, advance, ok, ite_true, Bool.false_eq_true, ite_false]
  simp [locked, nz, changes]

theorem competitor (link : Link) (old a b : Nat) (start : old ≠ 0) (nz : a ≠ 0)
    (first : link old a = true) (stale : link a b = false) :
    serial link old [⟨.advance, a, false⟩, ⟨.advance, b, false⟩] =
      ([7, 4], .known a) := by
  simp [serial, locked, start, first, stale, emit, advance, changes, nz]

end FloorTrace
