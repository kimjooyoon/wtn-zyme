import Std
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace Comparison

abbrev Words := List UInt64

structure Diff where
  pos : Nat
  expected : Option UInt64
  actual : Option UInt64
  deriving DecidableEq

def first (n : Nat) : Words → Words → Option Diff
  | [], [] => none
  | x :: _, [] => some ⟨n, some x, none⟩
  | [], y :: _ => some ⟨n, none, some y⟩
  | x :: xs, y :: ys =>
    if x = y then first (n+1) xs ys else some ⟨n, some x, some y⟩

theorem exact (e a : Words) (n : Nat) : first n e a = none ↔ e = a := by
  induction e generalizing n a with
  | nil => cases a <;> simp [first]
  | cons x xs ih =>
    cases a with
    | nil => simp [first]
    | cons y ys => by_cases h : x = y <;> simp [first,h,ih]

def Located (n : Nat) (e a : Words) (d : Diff) : Prop :=
  ∃ i, d.pos = n + i ∧ e.take i = a.take i ∧
    e[i]? = d.expected ∧ a[i]? = d.actual ∧ d.expected ≠ d.actual

theorem earliest (e a : Words) (n : Nat) (d : Diff) (h : first n e a = some d) :
    Located n e a d := by
  induction e generalizing n a with
  | nil =>
    cases a with
    | nil => simp [first] at h
    | cons y ys =>
      simp only [first,Option.some.injEq] at h
      subst d
      exact ⟨0, by simp⟩
  | cons x xs ih =>
    cases a with
    | nil =>
      simp only [first,Option.some.injEq] at h
      subst d
      exact ⟨0, by simp⟩
    | cons y ys =>
      by_cases same : x = y
      · simp only [first,ite_eq_left same] at h
        obtain ⟨i,pos,pre,u,v,ne⟩ := ih ys (n+1) h
        exact ⟨i+1,by omega,by simp [same,pre],by simpa using u,by simpa using v,ne⟩
      · simp only [first,ite_eq_right same,Option.some.injEq] at h
        subst d
        exact ⟨0,by simp [same]⟩

def index (e chunk : Words) : Nat :=
  ((e.zip chunk).findIdx? (fun p => p.1 != p.2)).getD e.length

theorem matched_head (x : UInt64) (e chunk : Words) :
    index (x :: e) (x :: chunk) = index e chunk + 1 := by
  simp [index,List.findIdx?_cons]

theorem mismatch (e c rest : Words) (n : Nat) (bad : e.take c.length ≠ c) :
    index e c < c.length ∧ index e c ≤ e.length ∧
    first n e (c ++ rest) = some ⟨n + index e c, e[index e c]?, c[index e c]?⟩ := by
  induction c generalizing e n with
  | nil => simp at bad
  | cons y ys ih =>
    cases e with
    | nil => simp [index,first]
    | cons x xs =>
      by_cases same : x = y
      · subst y
        simp at bad
        obtain ⟨lt,le,h⟩ := ih xs (n+1) bad
        rw [matched_head]
        simp [first,lt,le,h,Nat.add_assoc,Nat.add_comm 1]
      · simp [index,List.findIdx?_cons,first,same]

theorem skip (pre e a : Words) (n : Nat) :
    first n (pre ++ e) (pre ++ a) = first (n + pre.length) e a := by
  induction pre generalizing n with
  | nil => simp
  | cons x xs ih => simp [first,ih,Nat.add_assoc,Nat.add_comm 1]

structure Cursor where
  offset : Nat
  error : Option Diff
  deriving DecidableEq

def push (ref : Words) (s : Cursor) (c : Words) : Cursor :=
  let e := ref.drop s.offset
  if s.error.isSome then s
  else if e.take c.length = c then ⟨s.offset+c.length, none⟩
  else
    let i := index e c
    ⟨s.offset, some ⟨s.offset+i, e[i]?, c[i]?⟩⟩

def finish (ref : Words) (s : Cursor) : Option Diff :=
  s.error.orElse fun _ => ref[s.offset]?.map (fun x => ⟨s.offset,some x,none⟩)

def compare (ref : Words) (cs : List Words) := finish ref (cs.foldl (push ref) ⟨0,none⟩)

theorem sticky (ref : Words) (cs : List Words) (n : Nat) (d : Diff) :
    cs.foldl (push ref) ⟨n,some d⟩ = ⟨n,some d⟩ := by
  induction cs with
  | nil => rfl
  | cons _ _ ih => simpa [push] using ih

theorem safe (ref : Words) (cs : List Words) (s : Cursor) (h : s.offset ≤ ref.length) :
    (cs.foldl (push ref) s).offset ≤ ref.length := by
  induction cs generalizing s with
  | nil => exact h
  | cons c _ ih =>
    apply ih
    simp only [push]
    split
    · exact h
    split
    · rename_i pre
      have len := congrArg List.length pre
      simp only [List.length_take,List.length_drop] at len
      simp only
      omega
    · exact h

theorem stop (ref : Words) (n : Nat) :
    finish ref ⟨n,none⟩ = first n (ref.drop n) [] := by
  have h := List.head?_drop (l := ref) (i := n)
  simp only [finish,←h]
  cases ref.drop n <;> rfl

theorem resume (ref : Words) (cs : List Words) (n : Nat) :
    finish ref (cs.foldl (push ref) ⟨n,none⟩) = first n (ref.drop n) cs.flatten := by
  induction cs generalizing n with
  | nil => exact stop ref n
  | cons c cs ih =>
    simp only [List.foldl_cons,List.flatten_cons,push,Option.isSome_none,Bool.false_eq_true,↓reduceIte]
    by_cases h : (ref.drop n).take c.length = c
    · rw [ite_eq_left h, ih, ←List.drop_drop, ←skip c]
      have cat := List.take_append_drop c.length (ref.drop n)
      rw [h] at cat
      rw [cat]
    · rw [ite_eq_right h,sticky,(mismatch _ _ _ _ h).2.2]
      rfl

theorem partition (ref : Words) (cs : List Words) :
    compare ref cs = first 0 ref cs.flatten := by
  simpa [compare] using resume ref cs 0

theorem accepted (ref : Words) (cs : List Words) :
    compare ref cs = none ↔ ref = cs.flatten := by
  rw [partition, exact]

theorem rejected (ref : Words) (cs : List Words) (d : Diff) (h : compare ref cs = some d) :
    ref.take d.pos = cs.flatten.take d.pos ∧ ref[d.pos]? = d.expected ∧
    cs.flatten[d.pos]? = d.actual ∧ d.expected ≠ d.actual := by
  rw [partition] at h
  obtain ⟨i,pos,rest⟩ := earliest _ _ _ _ h
  simpa [pos] using rest

open Lean

def audit (names : List Name) : Elab.Command.CommandElabM Unit := do
  for n in names do
    unless (← getEnv).find? n |>.any (·.isTheorem) do throwError "{n}"
    for ax in ← Lean.collectAxioms n do
      unless [``propext,``Classical.choice,``Quot.sound].contains ax do throwError "{n} {ax}"

end Comparison
