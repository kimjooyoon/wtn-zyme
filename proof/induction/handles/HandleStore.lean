import Window

namespace Handles

abbrev lastId : Nat := 4294967295
abbrev Entry (α : Type) := Nat × α
abbrev Insert (α : Type) := Bool × α
abbrev Change (α : Type) := Option (Insert α)

def capacity (q : Bool) := if q then 2 else 8

structure Store (α : Type) where
  serial : Nat := 0
  queue : Bool → List (Entry α) := fun _ => []

def Valid (s : Store α) :=
  s.serial ≤ lastId ∧ ∀ q, (s.queue q).length ≤ capacity q ∧
    ∀ e ∈ s.queue q, 0 < e.1 ∧ e.1 ≤ s.serial

def enqueue (limit : Nat) (xs : List α) (x : α) :=
  (if xs.length = limit then xs.tail else xs) ++ [x]

def remember (s : Store α) (x : Insert α) : Store α :=
  ⟨s.serial+1,fun q =>
    if q = x.1 then enqueue (capacity q) (s.queue q) (s.serial+1,x.2) else s.queue q⟩

def step (s : Store α) : Change α → Store α
  | none => s
  | some x => if s.serial < lastId then remember s x else s

def run (s : Store α) (events : List (Change α)) := events.foldl step s

def accepted (s : Store α) (events : List (Change α)) :=
  (events.filterMap id).take (lastId - s.serial)

def matchesId (key : Nat) (e : Entry α) : Bool := e.1 == key

def record (s : Store α) (key : Nat) :=
  (s.queue false ++ s.queue true).find? (matchesId key)

theorem empty_valid : Valid (α := α) {} := by
  simp [Valid]

theorem positive (q : Bool) : 0 < capacity q := by cases q <;> decide

theorem newest {n : Nat} {xs : List α} (small : xs.length ≤ n) (pos : 0 < n) (x : α) :
    (enqueue n xs x).reverse = (x :: xs.reverse).take n := by
  have keep : (x :: xs.reverse).take n = (((xs ++ [x]).reverse).take n) := by simp
  rw [keep,List.take_reverse,List.length_append,List.length_singleton]
  unfold enqueue
  split
  · rename_i eq
    rw [eq,show n + 1 - n = 1 by omega]
    cases xs with
    | nil => simp at eq; omega
    | cons => rfl
  · rename_i ne
    rw [show xs.length + 1 - n = 0 by omega]
    rfl

theorem remember_valid {s : Store α} (ok : Valid s) (room : s.serial < lastId) (x : Insert α) :
    Valid (remember s x) := by
  refine ⟨room,fun q => ?_⟩
  obtain ⟨len,keys⟩ := ok.2 q
  simp only [remember]
  split
  · constructor
    · rw [← List.length_reverse,newest len (positive q),List.length_take]
      exact Nat.min_le_left _ _
    · intro e mem
      have rev := List.mem_reverse.mpr mem
      rw [newest len (positive q)] at rev
      rcases List.mem_cons.mp (List.mem_of_mem_take rev) with rfl | tail
      · exact ⟨Nat.succ_pos _,Nat.le_refl _⟩
      · obtain ⟨lo,hi⟩ := keys e (List.mem_reverse.mp tail)
        exact ⟨lo,Nat.le_succ_of_le hi⟩
  · exact ⟨len,fun e he => ⟨(keys e he).1,Nat.le_succ_of_le (keys e he).2⟩⟩

theorem step_valid {s : Store α} (ok : Valid s) (cmd : Change α) : Valid (step s cmd) := by
  cases cmd with
  | none => exact ok
  | some x =>
    rw [step]
    split
    · exact remember_valid ok (by assumption) x
    · exact ok

theorem run_valid {s : Store α} (ok : Valid s) (events : List (Change α)) :
    Valid (run s events) := by
  induction events generalizing s with
  | nil => exact ok
  | cons x xs ih => exact ih (step_valid ok x)

theorem saturated {s : Store α} (stop : lastId ≤ s.serial) (events : List (Change α)) :
    run s events = s := by
  induction events with
  | nil => rfl
  | cons cmd rest ih =>
    change run (step s cmd) rest = s
    cases cmd <;> simp [step,Nat.not_lt.mpr stop,ih]

theorem clip (s : Store α) (events : List (Change α)) :
    run s events = (accepted s events).foldl remember s := by
  induction events generalizing s with
  | nil => simp [run,accepted]
  | cons cmd rest ih =>
    change run (step s cmd) rest = _
    cases cmd with
    | none => simpa [accepted,step] using ih s
    | some x =>
      by_cases room : s.serial < lastId
      · have space : lastId - s.serial = (lastId - (s.serial+1)) + 1 := by omega
        rw [step,ite_eq_left room,ih]
        simp only [accepted,List.filterMap_cons,id_eq,space,List.take_succ_cons,List.foldl_cons]
        rfl
      · rw [step,ite_eq_right room,saturated (Nat.le_of_not_lt room)]
        simp [accepted,Nat.sub_eq_zero_of_le (Nat.le_of_not_lt room)]

theorem raw_count (s : Store α) (xs : List (Insert α)) :
    (xs.foldl remember s).serial = s.serial + xs.length := by
  induction xs generalizing s with
  | nil => simp
  | cons x xs ih => simp [ih,remember,Nat.add_comm,Nat.add_left_comm]

theorem serial {s : Store α} (ok : Valid s) (events : List (Change α)) :
    (run s events).serial = min lastId (s.serial + (events.filterMap id).length) := by
  rw [clip,raw_count,accepted,List.length_take]
  have := ok.1
  omega

end Handles
