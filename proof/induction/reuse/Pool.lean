import Machine
import Layout

namespace Reuse

open Zyme (Node)

def refs : Node → List Nat
  | .bin _ a b => if a = b then [a] else [b,a]
  | .root _ a => [a]
  | _ => []

theorem refs_unique (n : Node) : (refs n).Nodup := by
  cases n <;> simp [refs]
  split <;> simp_all [Ne.symm]

theorem operands (op : Zyme.Op) (a b : Nat) :
    a ∈ refs (.bin op a b) ∧ b ∈ refs (.bin op a b) := by
  simp only [refs]
  split <;> simp_all

def constant : Node → Bool
  | .lit .. | .slot .. => true
  | _ => false

def amount : List Node → Nat
  | [] => 0
  | n :: ns => (constant n).toNat + amount ns

def endAt (i : Nat) : List Node → Nat → Nat
  | [] => fun _ => 0
  | n :: ns => fun k => max (if k ∈ refs n then i else 0) (endAt (Zyme.next i n) ns k)

def ordered (i : Nat) : List Node → Bool
  | [] => true
  | n :: ns => (refs n).all (· < i) && ordered (Zyme.next i n) ns

structure Policy where
  fixed : Nat
  last : Nat → Nat

def policy (ns : List Node) : Policy := ⟨amount ns,endAt 0 ns⟩

def Live (p : Policy) (i k : Nat) := k < i ∧ i ≤ p.last k

structure Pool where
  used : Nat
  count : Nat
  free : List Nat
  pos : Nat → Nat

def initial (p : Policy) : Pool := ⟨0,p.fixed,[],fun _ => 0⟩

structure Sound (p : Policy) (i : Nat) (s : Pool) : Prop where
  low : s.used ≤ p.fixed
  high : p.fixed ≤ s.count
  budget : s.count + s.used ≤ p.fixed + i
  unique : s.free.Nodup
  inside : ∀ d ∈ s.free, p.fixed ≤ d ∧ d < s.count
  alloc : ∀ k, Live p i k → (s.pos k < s.used ∨ p.fixed ≤ s.pos k) ∧ s.pos k < s.count
  apart : ∀ k, Live p i k → s.pos k ∉ s.free
  injective : ∀ j k, Live p i j → Live p i k → s.pos j = s.pos k → j = k

theorem start (p : Policy) : Sound p 0 (initial p) := by
  constructor <;> simp [initial,Live]

def take (s : Pool) (base : Bool) : Nat × Pool :=
  if base then (s.used,{s with used := s.used + 1})
  else match s.free with
    | [] => (s.count,{s with count := s.count + 1})
    | d :: ds => (d,{s with free := ds})

structure Draw (p : Policy) (i : Nat) (s : Pool) (base : Bool) (d : Nat) (t : Pool) : Prop where
  next : t.used = s.used + base.toNat
  low : t.used ≤ p.fixed
  grows : s.count ≤ t.count
  budget : t.count + t.used ≤ p.fixed + (i+1)
  unique : t.free.Nodup
  subset : ∀ k ∈ t.free, k ∈ s.free
  range : (if base then d = s.used else p.fixed ≤ d) ∧ d < t.count
  disjoint : d ∉ t.free
  fresh : ∀ k, Live p i k → s.pos k ≠ d

variable {p : Policy} {i : Nat} {s t : Pool} {base : Bool} {d : Nat}

theorem take_ok (h : Sound p i s) (room : s.used + base.toNat ≤ p.fixed) :
    Draw p i s base (take s base).1 (take s base).2 := by
  have hi := h.high
  have cost := h.budget
  cases base with
  | true =>
    simp only [Bool.toNat_true] at room
    refine ⟨rfl,room,Nat.le_refl _,?_,h.unique,fun _ e => e,⟨rfl,?_⟩,?_,?_⟩
    · change s.count + (s.used + 1) ≤ _
      omega
    · change s.used < s.count
      omega
    · intro e
      have a : p.fixed ≤ s.used := (h.inside _ e).1
      omega
    · intro k hk
      have a := (h.alloc k hk).1
      change s.pos k ≠ s.used
      omega
  | false =>
    simp only [take,Bool.false_eq_true,ite_false]
    cases e : s.free with
    | nil =>
      refine ⟨rfl,h.low,Nat.le_succ _,?_,List.nodup_nil,fun _ u => (List.not_mem_nil u).elim,
        ⟨hi,Nat.lt_succ_self _⟩,?_,fun k hk => Nat.ne_of_lt (h.alloc k hk).2⟩
      · change s.count + 1 + s.used ≤ _
        omega
      · exact List.not_mem_nil
    | cons x xs =>
      have nd := h.unique
      rw [e,List.nodup_cons] at nd
      refine ⟨rfl,h.low,Nat.le_refl _,Nat.le.step cost,nd.2,?_,h.inside x (by simp [e]),nd.1,?_⟩
      · intro k hk
        rw [e]
        exact List.mem_cons_of_mem _ hk
      · intro k hk eq
        apply h.apart k hk
        rw [e]
        exact List.mem_cons.mpr (.inl eq)

def give (p : Policy) (i : Nat) (s : Pool) (ids : List Nat) :=
  (ids.filter fun k => decide (p.fixed ≤ s.pos k ∧ p.last k = i)).map s.pos

theorem given {ids : List Nat} {x : Nat} :
    x ∈ give p i s ids ↔ ∃ k ∈ ids, p.fixed ≤ s.pos k ∧ p.last k = i ∧ s.pos k = x := by
  simp [give,and_assoc]

theorem give_unique (h : Sound p i s) {ids : List Nat}
    (uniq : ids.Nodup) (valid : ∀ k ∈ ids, Live p i k) : (give p i s ids).Nodup := by
  induction ids with
  | nil => simp [give]
  | cons a ids ih =>
    obtain ⟨ne,rest⟩ := List.nodup_cons.mp uniq
    obtain ⟨ha,ok⟩ := List.forall_mem_cons.mp valid
    have tail := ih rest ok
    have sep : s.pos a ∉ give p i s ids := by
      intro mem
      obtain ⟨k,hk,_,_,eq⟩ := given.mp mem
      exact ne ((h.injective k a (ok k hk) ha eq) ▸ hk)
    simp only [give,List.filter_cons]
    split
    · exact List.nodup_cons.mpr ⟨sep,tail⟩
    · exact tail

def put (p : Policy) (i : Nat) (s : Pool) (ids : List Nat) (d : Nat) (t : Pool) : Pool :=
  { t with free := give p i s ids ++ t.free, pos := Layout.write s.pos i d }

theorem old {k : Nat} (ids : List Nat) (hk : k < i) :
    (put p i s ids d t).pos k = s.pos k := by
  simp [put,Layout.write,Nat.ne_of_lt hk]

theorem current (ids : List Nat) :
    (put p i s ids d t).pos i = d := by
  simp [put,Layout.write]

theorem put_ok (h : Sound p i s) (r : Draw p i s base d t) {ids : List Nat}
    (uniq : ids.Nodup) (valid : ∀ k ∈ ids, Live p i k) :
    Sound p (i+1) (put p i s ids d t) := by
  have hi := h.high
  have grows := r.grows
  have nxt := r.next
  have before : ∀ k, Live p (i+1) k → k ≠ i → Live p i k := by
    unfold Live
    intros
    omega
  have distinct : ∀ k, Live p (i+1) k → k ≠ i → (put p i s ids d t).pos k ≠ d := by
    intro k hk ne
    rw [old ids (before k hk ne).1]
    exact r.fresh k (before k hk ne)
  refine ⟨r.low,Nat.le_trans hi grows,r.budget,?_,?_,?_,?_,?_⟩
  · refine List.nodup_append.mpr ⟨give_unique h uniq valid,r.unique,?_⟩
    intro a ha b hb eq
    obtain ⟨k,hk,_,_,rfl⟩ := given.mp ha
    exact h.apart k (valid k hk) (r.subset _ (eq.symm ▸ hb))
  · intro x mem
    change x ∈ give p i s ids ++ t.free at mem
    change p.fixed ≤ x ∧ x < t.count
    rcases List.mem_append.mp mem with ret | rem
    · obtain ⟨k,hk,lo,_,rfl⟩ := given.mp ret
      exact ⟨lo,Nat.lt_of_lt_of_le (h.alloc k (valid k hk)).2 grows⟩
    · have bound := h.inside _ (r.subset x rem)
      omega
  · intro k hk
    change (_ < t.used ∨ _) ∧ _ < t.count
    by_cases eq : k = i
    · subst k
      rw [current]
      have bound := r.range
      cases base <;> simp at nxt bound <;> omega
    · have live := before k hk eq
      rw [old ids live.1]
      have bound := h.alloc k live
      omega
  · intro k hk mem
    change (put p i s ids d t).pos k ∈ give p i s ids ++ t.free at mem
    by_cases eq : k = i
    · subst k
      rw [current] at mem
      rcases List.mem_append.mp mem with ret | rem
      · obtain ⟨j,hj,_,_,eq⟩ := given.mp ret
        exact r.fresh j (valid j hj) eq
      · exact r.disjoint rem
    · have live := before k hk eq
      rw [old ids live.1] at mem
      rcases List.mem_append.mp mem with ret | rem
      · obtain ⟨j,hj,_,last,same⟩ := given.mp ret
        have e := h.injective j k (valid j hj) live same
        subst j
        exact Nat.not_succ_le_self i (last ▸ hk.2)
      · exact h.apart k live (r.subset _ rem)
  · intro j k hj hk eq
    by_cases a : j = i
    · subst j
      rw [current] at eq
      exact (Classical.byContradiction fun ne => distinct k hk ne eq.symm : k = i).symm
    by_cases b : k = i
    · subst k
      rw [current] at eq
      exact (distinct j hj a eq).elim
    have u := before j hj a
    have v := before k hk b
    rw [old ids u.1,old ids v.1] at eq
    exact h.injective j k u v eq

end Reuse
