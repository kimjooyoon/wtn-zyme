import Std

namespace Quotes

abbrev Answer := Except Nat Nat
abbrev Table := Nat → Option Nat

def sound (read : Nat → Answer) (saved : Table) : Prop :=
  ∀ k v, saved k = some v → read k = .ok v

def get (read : Nat → Answer) (saved : Table) (k : Nat) : Answer :=
  match saved k with
  | none => read k
  | some v => .ok v

def record (saved : Table) (k : Nat) (save : Bool) (reply : Answer) : Table :=
  match save, reply with
  | true, .ok v => fun j => if j = k then some v else saved j
  | _, _ => saved

theorem hit {read saved} (h : sound read saved) (k : Nat) : get read saved k = read k := by
  unfold get
  cases hk : saved k with
  | none => rfl
  | some v => exact (h k v hk).symm

theorem failed (s : Table) (k reason : Nat) (save : Bool) :
    record s k save (.error reason) = s := by cases save <;> rfl

theorem keep {read saved} (h : sound read saved) (k : Nat) (save : Bool) :
    sound read (record saved k save (get read saved k)) := by
  rw [hit h]
  cases save with
  | false => exact h
  | true =>
    cases ans : read k with
    | error => exact h
    | ok val =>
      intro j v found
      by_cases e : j = k
      · subst j
        simp [record] at found
        exact found ▸ ans
      · exact h j v (by simpa [record,e] using found)

def run (read : Nat → Answer) (save : Nat → Bool) (s : Table) : List Nat → List Answer
  | [] => []
  | k :: rest =>
    let reply := get read s k
    reply :: run read save (record s k (save k) reply) rest

theorem ordered {read saved} (h : sound read saved) (save : Nat → Bool) (keys : List Nat) :
    run read save saved keys = keys.map read := by
  induction keys generalizing saved with
  | nil => rfl
  | cons k rest ih =>
    simp only [run, List.map]
    rw [ih (keep h k (save k)), hit h]

theorem fresh (read : Nat → Answer) (save : Nat → Bool) (keys : List Nat) :
    run read save (fun _ => none) keys = keys.map read := by
  exact ordered (by simp [sound]) save keys

theorem slots (read : Nat → Answer) (save : Nat → Bool) (keys ids : List Nat)
    (names : Nat → Nat) (agrees : ids.map names = keys) :
    run read save (fun _ => none) (ids.map names) = keys.map read := by
  rw [agrees, fresh]

structure Metrics where
  median : Nat
  tail : Nat
  rss : Nat
  size : Nat

def within (x y : Metrics) : Bool :=
  decide (100 * y.median ≤ 97 * x.median ∧ 100 * y.tail ≤ 103 * x.tail ∧
    100 * y.rss ≤ 103 * x.rss ∧ 100 * y.size ≤ 97 * x.size)

theorem two_windows (a b c d : Metrics) :
    (within a b && within c d) = true ↔
      (100 * b.median ≤ 97 * a.median ∧ 100 * b.tail ≤ 103 * a.tail ∧
       100 * b.rss ≤ 103 * a.rss ∧ 100 * b.size ≤ 97 * a.size) ∧
      (100 * d.median ≤ 97 * c.median ∧ 100 * d.tail ≤ 103 * c.tail ∧
       100 * d.rss ≤ 103 * c.rss ∧ 100 * d.size ≤ 97 * c.size) := by
  simp [within]

end Quotes
