import Refine

namespace PassGraph

open Zyme Adaptive

structure Frame (α : Type) where
  k : α
  a : α
  b : α
  c : α
  d : α
  test : α
  arg : α
  deriving DecidableEq

abbrev Layout := Frame Nat
abbrev Packed := Frame UInt8

def narrow (r : Layout) : Packed :=
  ⟨.ofNat r.k,.ofNat r.a,.ofNat r.b,.ofNat r.c,.ofNat r.d,.ofNat r.test,.ofNat r.arg⟩

def widen (p : Packed) : Layout :=
  ⟨p.k.toNat,p.a.toNat,p.b.toNat,p.c.toNat,p.d.toNat,p.test.toNat,p.arg.toNat⟩

def links (r : Layout) : Rows :=
  [[9,r.k,0],[0,r.a,0],[0,r.b,0],[0,r.c,0],[0,r.d,0]]

def slots (r : Layout) := [r.k,r.a,r.b,r.c,r.d]

def words (r : Layout) : Rows :=
  let base := List.replicate 5 [r.test,r.arg,r.arg]
  let x := (base.set r.a [10,0,0]).set r.b [10,1,0]
  (x.set r.c [10,2,0]).set r.d [10,3,0]

def extract (code : Rows) : Rows → Option Layout
  | [[9,k,0],[0,a,0],[0,b,0],[0,c,0],[0,d,0]] => do
    let [op,i,_] ← code[k]? | none
    return ⟨k,a,b,c,d,op,i⟩
  | _ => none

def pack (q : Packet) : Option Packed :=
  if Direct.pattern q.code q.roots then (extract q.code q.roots).map narrow else none

structure Matches (code roots : Rows) (r : Layout) : Prop where
  ids : roots = links r
  size : code.length = 5
  op : r.test = 35 ∨ r.test = 40
  guardAt : code[r.k]? = some [r.test,r.arg,r.arg]
  first : code[r.a]? = some [10,0,0]
  second : code[r.b]? = some [10,1,0]
  third : code[r.c]? = some [10,2,0]
  fourth : code[r.d]? = some [10,3,0]

variable {code roots : Rows} {r : Layout}

theorem matched (hot : Direct.pattern code roots = true) :
    ∃ r, Matches code roots r := by
  unfold Direct.pattern at hot
  split at hot
  · rename_i k a b c d
    obtain ⟨size,test,h0,h1,h2,h3⟩ := of_decide_eq_true hot
    unfold Direct.selfTest at test
    split at test
    · rename_i op i j lookup
      obtain ⟨sign,rfl⟩ := of_decide_eq_true test
      exact ⟨⟨k,a,b,c,d,op,i⟩,rfl,size,sign,lookup,h0,h1,h2,h3⟩
    · contradiction
  · contradiction

theorem selected (m : Matches code roots r) :
    Direct.pattern code roots = true ∧ extract code roots = some r := by
  rw [m.ids]
  constructor
  · simp only [links,Direct.pattern,decide_eq_true_eq]
    refine ⟨m.size,?_,m.first,m.second,m.third,m.fourth⟩
    rw [m.guardAt,Direct.selfTest]
    exact decide_eq_true ⟨m.op,rfl⟩
  · simp [links,extract,m.guardAt]

theorem bounds (m : Matches code roots r) :
    r.k < 5 ∧ r.a < 5 ∧ r.b < 5 ∧ r.c < 5 ∧ r.d < 5 := by
  have fits {i : Nat} {v : List Nat} (eq : code[i]? = some v) : i < 5 :=
    m.size ▸ (List.getElem?_eq_some_iff.mp eq).choose
  exact ⟨fits m.guardAt,fits m.first,fits m.second,fits m.third,fits m.fourth⟩

theorem distinct (m : Matches code roots r) : (slots r).Nodup := by
  have apart {i j : Nat} {x y : List Nat} (l : code[i]? = some x)
      (h : code[j]? = some y) (ne : x ≠ y) : i ≠ j := by
    rintro rfl
    exact ne (Option.some.inj (l.symm.trans h))
  have other : r.test ≠ 10 := by have := m.op; omega
  simp only [slots,List.nodup_cons,List.mem_cons,List.not_mem_nil,or_false,not_or,
    List.nodup_nil,not_false_eq_true,and_true]
  exact ⟨⟨apart m.guardAt m.first (by simp [other]),apart m.guardAt m.second (by simp [other]),
    apart m.guardAt m.third (by simp [other]),apart m.guardAt m.fourth (by simp [other])⟩,
    ⟨apart m.first m.second (by decide),apart m.first m.third (by decide),
      apart m.first m.fourth (by decide)⟩,
    ⟨apart m.second m.third (by decide),apart m.second m.fourth (by decide)⟩,
    apart m.third m.fourth (by decide)⟩

theorem cover (m : Matches code roots r) {i : Nat} (hi : i < 5) : i ∈ slots r := by
  have subset : slots r ⊆ List.range 5 := by
    obtain ⟨k,a,b,c,d⟩ := bounds m
    simp [slots,List.cons_subset,k,a,b,c,d]
  apply Classical.byContradiction
  intro missing
  have many := List.nodup_cons.mpr (show i ∉ slots r ∧ (slots r).Nodup from ⟨missing,distinct m⟩)
  have bad := many.length_le_of_subset (List.cons_subset.mpr ⟨List.mem_range.mpr hi,subset⟩)
  simp [slots] at bad

end PassGraph
