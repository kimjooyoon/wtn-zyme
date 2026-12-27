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

abbrev Pair := Nat × Nat

structure Terms where
  revision : Pair
  buyer : Nat
  demand : Nat
  budget : Option Nat
  deriving DecidableEq

structure Subject where
  terms : Terms
  eligible : Bool

def accepts (old next : Subject) : Bool :=
  old.eligible && next.eligible && decide (old.terms = next.terms)

theorem blocked (a b : Subject) (h : a.eligible = false ∨ b.eligible = false ∨
    a.terms.revision ≠ b.terms.revision ∨ a.terms.buyer ≠ b.terms.buyer ∨
    a.terms.demand ≠ b.terms.demand ∨ a.terms.budget ≠ b.terms.budget) :
    accepts a b = false := by
  by_cases eq : a.terms = b.terms
  · simp [eq] at h
    rcases h with ha | hb <;> simp [accepts, *]
  · simp [accepts, eq]

def readWith (subject : Nat → Subject) (derive : Terms → Nat)
    (render : Nat → Nat → Answer) (fallback : Nat → Answer) (prior : Nat → Nat) (k : Nat) :=
  let a := subject (prior k)
  let b := subject k
  if b.eligible then render k (derive (if accepts a b then a.terms else b.terms))
  else fallback k

theorem rebound (subject : Nat → Subject) (derive : Terms → Nat)
    (render : Nat → Nat → Answer) (fallback : Nat → Answer) (prior : Nat → Nat) :
    readWith subject derive render fallback prior =
      fun k => if (subject k).eligible then render k (derive (subject k).terms) else fallback k := by
  funext k
  by_cases h : (subject (prior k)).terms = (subject k).terms <;>
    simp [readWith, accepts, h]

def series (base step span count : Nat) : List Nat :=
  (List.range count).map fun i => base + i * step % span

theorem bounded {i step span : Nat} (hi : i < 256) (hs : step < 65536)
    (hw : 0 < span) : i * step ≤ 16711425 ∧ i * step % span < span :=
  ⟨Nat.mul_le_mul (show i ≤ 255 by omega) (show step ≤ 65535 by omega),
    Nat.mod_lt _ hw⟩

def publish (pin entry finish : Pair) (answers : List Answer) : Option (List Answer) :=
  if entry = pin ∧ finish = pin then some answers else none

theorem stale (pin entry finish : Pair) (answers : List Answer)
    (h : entry ≠ pin ∨ finish ≠ pin) : publish pin entry finish answers = none := by
  rcases h with h | h <;> simp [publish, h]

theorem expanded (subject : Nat → Subject) (derive : Terms → Nat)
    (render : Nat → Nat → Answer) (fallback : Nat → Answer) (prior : Nat → Nat)
    (save : Nat → Bool) (pin : Pair) (base step span count : Nat) :
    publish pin pin pin (run (readWith subject derive render fallback prior) save
      (fun _ => none) (series base step span count)) =
      some ((List.range count).map fun i =>
        let k := base + i * step % span
        if (subject k).eligible then render k (derive (subject k).terms) else fallback k) := by
  rw [fresh, rebound]
  simp [publish, series, List.map_map, Function.comp_def]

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
