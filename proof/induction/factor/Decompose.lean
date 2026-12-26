import Search
import Pattern

namespace Factor

variable {α : Type}

def word (xs : List α) (i : Nat) := xs[i]?

def runLength (event : α → Bool) (xs : List α) :=
  (xs.reverse.takeWhile event).length

def front (xs : List α) (c : Cut) := (xs.reverse.drop c.span).reverse
def unit (xs : List α) (c : Cut) := (xs.reverse.take c.width).reverse
def once (xs : List α) (c : Cut) := xs.take (xs.length - c.saved)
def Cut.more (c : Cut) := c.saved / c.width

theorem shift {xs : List α} {n w : Nat} (rep : Period (word xs) n w) (k : Nat)
    (room : k+w ≤ n) : (xs.drop w).take k = xs.take k := by
  apply List.ext_getElem?
  intro i
  by_cases ok : i < k
  · rw [List.getElem?_take_of_lt ok,List.getElem?_take_of_lt ok,List.getElem?_drop,Nat.add_comm w]
    exact (rep.2.2 i (by omega)).symm
  · rw [List.getElem?_take_eq_none (Nat.le_of_not_gt ok),
        List.getElem?_take_eq_none (Nat.le_of_not_gt ok)]

theorem tile {xs : List α} {n w : Nat} (rep : Period (word xs) n w) (k : Nat)
    (room : k*w ≤ n) : xs.take (k*w) = Pattern.copies (xs.take w) k := by
  induction k with
  | zero => simp [Pattern.copies]
  | succ k ih =>
    rw [Nat.succ_mul] at room
    rw [Nat.succ_mul,Nat.add_comm,List.take_add,shift rep _ room,ih (by omega),Pattern.copies]

theorem snoc (xs : List α) (k : Nat) :
    Pattern.copies xs (k+1) = Pattern.copies xs k ++ xs := by
  induction k with
  | zero => simp [Pattern.copies]
  | succ k ih =>
    rw [Pattern.copies,ih,← List.append_assoc,←Pattern.copies,ih]

theorem reverseCopies (xs : List α) (k : Nat) :
    (Pattern.copies xs k).reverse = Pattern.copies xs.reverse k := by
  induction k with
  | zero => rfl
  | succ k ih => rw [Pattern.copies,List.reverse_append,ih,←snoc]

variable {event : α → Bool} {xs : List α} {c : Cut}

theorem within (event : α → Bool) (xs : List α) : runLength event xs ≤ xs.length := by
  have h := (List.takeWhile_prefix (l := xs.reverse) event).length_le
  simpa only [runLength,List.length_reverse] using h

theorem marked (p : α → Bool) (ys : List α) {x : α} (h : x ∈ ys.takeWhile p) : p x = true := by
  induction ys with
  | nil => simp at h
  | cons y ys ih =>
    rw [List.takeWhile_cons] at h
    split at h
    · rcases List.mem_cons.mp h with rfl|later
      · assumption
      · exact ih later
    · contradiction

theorem allCommands (fit : Fits (word xs.reverse) (runLength event xs) c) :
    ∀ x ∈ unit xs c, event x = true := by
  have w : c.width ≤ runLength event xs := Nat.le_trans fit.2.2.1.2.1 fit.2.1
  intro x hx
  apply marked event xs.reverse
  rw [unit,List.mem_reverse] at hx
  have cut : xs.reverse.take c.width = (xs.reverse.takeWhile event).take c.width := by
    have h := List.take_append_of_le_length (l₂ := xs.reverse.dropWhile event) w
    rwa [List.takeWhile_append_dropWhile] at h
  exact List.mem_of_mem_take (cut ▸ hx)

theorem size (fit : Fits (word xs.reverse) (runLength event xs) c) :
    (unit xs c).length = c.width ∧ (front xs c).length + c.span = xs.length := by
  have hi := Nat.le_trans fit.2.1 (within event xs)
  have w := Nat.le_trans fit.2.2.1.2.1 hi
  simp [unit,front,Nat.min_eq_left w,Nat.sub_add_cancel hi]

theorem whole (fit : Fits (word xs.reverse) (runLength event xs) c) :
    0 < c.more ∧ (c.more+1)*c.width = c.span := by
  have div : c.width ∣ c.saved := (Nat.dvd_add_iff_left (Nat.dvd_refl _)).mpr fit.2.2.2
  have exactSize : c.more*c.width = c.saved := Nat.div_mul_cancel div
  constructor
  · have pos := fit.1
    cases h : c.more with
    | zero => rw [h,Nat.zero_mul] at exactSize; omega
    | succ => omega
  · rw [Nat.succ_mul,exactSize,Cut.span]

theorem reconstruct (fit : Fits (word xs.reverse) (runLength event xs) c) :
    xs = front xs c ++ Pattern.copies (unit xs c) (c.more+1) := by
  have parts := tile fit.2.2.1 (c.more+1) (Nat.le_of_eq (whole fit).2)
  rw [(whole fit).2] at parts
  calc
    xs = ((xs.reverse.take c.span) ++ xs.reverse.drop c.span).reverse := by simp
    _ = _ := by rw [parts,List.reverse_append,reverseCopies]; rfl

theorem retained (fit : Fits (word xs.reverse) (runLength event xs) c) :
    once xs c = front xs c ++ unit xs c := by
  have len : xs.length-c.saved = (front xs c ++ unit xs c).length := by
    rw [List.length_append,(size fit).1]
    have h := (size fit).2
    unfold Cut.span at h
    omega
  have shape := reconstruct fit
  rw [Pattern.copies,←List.append_assoc] at shape
  rw [once,len]
  exact (congrArg (List.take (front xs c ++ unit xs c).length) shape).trans List.take_left

theorem eventIndex (fit : Fits (word xs.reverse) (runLength event xs) c) :
    ((once xs c).filter event).length - c.width = ((front xs c).filter event).length := by
  rw [retained fit,List.filter_append,List.filter_eq_self.mpr (allCommands fit),
    List.length_append,(size fit).1,Nat.add_sub_cancel]

end Factor

run_cmd Rewards.audit [``Factor.shift,``Factor.tile,``Factor.snoc,``Factor.reverseCopies,
  ``Factor.within,``Factor.marked,``Factor.allCommands,``Factor.size,``Factor.whole,
  ``Factor.reconstruct,``Factor.retained,``Factor.eventIndex]
