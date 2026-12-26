import Assign

namespace Reuse

open Zyme (Node)

def mark (p : Policy) (i : Nat) : Node → Policy
  | .bin _ a b => ⟨p.fixed,Layout.write (Layout.write p.last a i) b i⟩
  | .root _ k => ⟨p.fixed,Layout.write p.last k i⟩
  | _ => ⟨p.fixed + 1,p.last⟩

def sweep (p : Policy) (i : Nat) : List Node → Policy
  | [] => p
  | n :: ns => sweep (mark p i n) (Zyme.next i n) ns

def forward (ns : List Node) := sweep ⟨0,fun _ => 0⟩ 0 ns

variable {p : Policy} {i : Nat}

theorem marked (n : Node) (k : Nat) :
    (mark p i n).last k = if k ∈ refs n then i else p.last k := by
  cases n with
  | slot | lit | root => simp [mark,Layout.write,refs]
  | bin op a b =>
    by_cases e : a = b
    · subst b
      by_cases l : k = a <;> simp [mark,Layout.write,refs,l]
    · by_cases l : k = a <;> by_cases r : k = b <;> simp_all [mark,Layout.write,refs]

theorem sweep_fixed (ns : List Node) : (sweep p i ns).fixed = p.fixed + amount ns := by
  induction ns generalizing p i with
  | nil => rfl
  | cons n ns ih =>
    rw [sweep,ih,amount]
    cases n <;> simp [mark,constant,Nat.add_assoc]

theorem sweep_last (ns : List Node) (k : Nat) (past : p.last k ≤ i) :
    (sweep p i ns).last k = max (p.last k) (endAt i ns k) := by
  induction ns generalizing p i with
  | nil => simp [sweep,endAt]
  | cons n ns ih =>
    have mono : i ≤ Zyme.next i n := by cases n <;> simp [Zyme.next]
    have next : (mark p i n).last k ≤ Zyme.next i n := by
      rw [marked]
      split <;> omega
    rw [sweep,ih next,marked]
    simp only [endAt]
    split <;> omega

theorem first_pass (ns : List Node) : forward ns = policy ns := by
  have fixed : (forward ns).fixed = amount ns := by simp [forward,sweep_fixed]
  have last : (forward ns).last = endAt 0 ns := by
    funext k
    unfold forward
    rw [sweep_last _ _ (Nat.le_refl 0),Nat.zero_max]
  unfold policy
  rw [← fixed,← last]

def twoPass (ns : List Node) := build (forward ns) 0 (initial (forward ns)) ns

theorem allocation (ns : List Node) : twoPass ns = layout ns := by
  simp only [twoPass,first_pass,layout]

end Reuse
