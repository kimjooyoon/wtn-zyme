import Projection

namespace Lanes

structure Trace (β : Type) where
  written : List β
  fault : Option Nat
  deriving DecidableEq

def prepend (ys : List β) (t : Trace β) : Trace β := ⟨ys ++ t.written,t.fault⟩

def retire (f : α → Option β) : Nat → List α → Trace β
  | _, [] => ⟨[],none⟩
  | i, x::xs =>
    match f x with
    | none => ⟨[],some i⟩
    | some y => prepend [y] (retire f (i+1) xs)

def writeBack (pack : β → List UInt64) (t : Trace β) (old : List UInt64) :=
  let committed := t.written.flatMap pack
  committed ++ old.drop committed.length

def rows (x : Ix m → α) := (List.finRange (8*m)).map x

def inputs (parts : List (Ix m → α)) (tail : List α) := parts.flatMap rows ++ tail

def schedule (f : α → Option β) (wide : (Ix m → α) → Option (Ix m → β)) :
    Nat → List (Ix m → α) → List α → Trace β
  | i, [], tail => retire f i tail
  | i, part::parts, tail =>
    match wide part with
    | some ys => prepend (rows ys) (schedule f wide (i+8*m) parts tail)
    | none => retire f i (inputs (part::parts) tail)

theorem rows_size (x : Ix m → α) : (rows x).length = 8*m := by simp [rows]

theorem prepend_assoc (xs ys : List β) (t : Trace β) :
    prepend xs (prepend ys t) = prepend (xs ++ ys) t := by
  simp [prepend,List.append_assoc]

theorem write_prefix {f : α → Option β} {xs : List α} {ys : List β}
    (pass : xs.mapM f = some ys) (i : Nat) (tail : List α) :
    retire f i (xs ++ tail) = prepend ys (retire f (i+xs.length) tail) := by
  induction xs generalizing ys i with
  | nil =>
    cases pass
    simp [prepend]
  | cons x xs ih =>
    rw [List.mapM_cons] at pass
    obtain ⟨y,head,more⟩ := Option.bind_eq_some_iff.mp pass
    obtain ⟨zs,rest,done⟩ := Option.bind_eq_some_iff.mp more
    cases done
    rw [List.cons_append,retire,head]
    change prepend [y] (retire f (i+1) (xs ++ tail)) = _
    rw [ih rest,prepend_assoc,List.length_cons,show i+1+xs.length = i+(xs.length+1) by omega]
    rfl

theorem pointwise {f : α → Option β} {x : Ix m → α} {y : Ix m → β}
    (ok : ∀ i, f (x i) = some (y i)) : (rows x).mapM f = some (rows y) := by
  unfold rows
  generalize List.finRange (8*m) = ids
  induction ids with
  | nil => rfl
  | cons j ids ih => simp [List.mapM_cons,ok,ih]

theorem schedule_eq {f : α → Option β} {wide : (Ix m → α) → Option (Ix m → β)}
    (sound : ∀ u v, wide u = some v → ∀ i, f (u i) = some (v i))
    (pos : Nat) (parts : List (Ix m → α)) (tail : List α) :
    schedule f wide pos parts tail = retire f pos (inputs parts tail) := by
  induction parts generalizing pos with
  | nil => rfl
  | cons p ps ih =>
    rw [schedule]
    cases got : wide p with
    | none => rfl
    | some v =>
      have eq : inputs (p::ps) tail = rows p ++ inputs ps tail := by simp [inputs]
      rw [eq,write_prefix (pointwise (sound p v got)),rows_size,ih]

theorem retire_ok {f : α → Option β} {xs : List α} {ys : List β} {i : Nat} :
    retire f i xs = ⟨ys,none⟩ ↔ xs.mapM f = some ys := by
  constructor
  · intro pass
    induction xs generalizing i ys with
    | nil => cases pass; rfl
    | cons x xs ih =>
      rw [retire] at pass
      cases h : f x with
      | none => rw [h] at pass; cases pass
      | some y =>
        rw [h] at pass
        cases more : retire f (i+1) xs with
        | mk rest fault =>
          rw [more] at pass
          cases pass
          simp [List.mapM_cons,h,ih more]
  · intro pass
    simpa [retire,prepend] using write_prefix pass i []

theorem retire_fault {f : α → Option β} {xs : List α} {ys : List β} {i j : Nat} :
    retire f i xs = ⟨ys,some j⟩ ↔ ∃ pre x tail, xs = pre ++ x::tail ∧
      pre.mapM f = some ys ∧ f x = none ∧ j = i + pre.length := by
  constructor
  · intro fail
    induction xs generalizing i ys with
    | nil => cases fail
    | cons x xs ih =>
      rw [retire] at fail
      cases h : f x with
      | none =>
        rw [h] at fail
        cases fail
        exact ⟨[],x,xs,rfl,rfl,h,rfl⟩
      | some y =>
        rw [h] at fail
        cases more : retire f (i+1) xs with
        | mk zs fault =>
          rw [more] at fail
          cases fail
          obtain ⟨pre,z,tail,rfl,pass,bad,jpos⟩ := ih more
          exact ⟨x::pre,z,tail,rfl,by simp [List.mapM_cons,h,pass],bad,
            by rw [List.length_cons]; omega⟩
  · rintro ⟨pre,x,tail,rfl,pass,bad,rfl⟩
    rw [write_prefix pass,retire,bad]
    simp [prepend]

theorem every {xs : List α} {ys : List β} {f : α → Option β} (ok : xs.mapM f = some ys) :
    ys.length = xs.length ∧ ∀ x ∈ xs, ∃ y ∈ ys, f x = some y := by
  induction xs generalizing ys with
  | nil => cases ok; simp
  | cons x xs ih =>
    rw [List.mapM_cons] at ok
    obtain ⟨y,h,more⟩ := Option.bind_eq_some_iff.mp ok
    obtain ⟨zs,pass,out⟩ := Option.bind_eq_some_iff.mp more
    cases out
    obtain ⟨size,all⟩ := ih pass
    refine ⟨by simp [size],?_⟩
    intro a mem
    rcases List.mem_cons.mp mem with rfl|rest
    · exact ⟨y,by simp,h⟩
    · obtain ⟨b,hb,yes⟩ := all a rest
      exact ⟨b,List.mem_cons_of_mem _ hb,yes⟩

theorem early {f : α → Option β} {p : Ix m → α} {i : Nat}
    (bad : ∃ j, f (p j) = none) (tail : List α) :
    ∃ ys j, retire f i (rows p ++ tail) = ⟨ys,some j⟩ ∧ i ≤ j ∧ j < i + 8*m := by
  obtain ⟨k,err⟩ := bad
  cases result : retire f i (rows p) with
  | mk ys fault =>
    cases fault with
    | none =>
      have pass := (every (retire_ok.mp result)).2
      obtain ⟨y,_,ok⟩ := pass (p k) (List.mem_map.mpr ⟨k,List.mem_finRange k,rfl⟩)
      rw [err] at ok
      contradiction
    | some j =>
      obtain ⟨pre,x,post,eq,good,no,rfl⟩ := retire_fault.mp result
      have len := rows_size p
      rw [eq,List.length_append,List.length_cons] at len
      refine ⟨ys,_,retire_fault.mpr ⟨pre,x,post++tail,by simp [eq],good,no,rfl⟩,by omega,by omega⟩

theorem packed_size {f : α → Option β} {pack : β → List UInt64} {w : Nat}
    (fixed : ∀ x y, f x = some y → (pack y).length = w)
    {xs : List α} {ys : List β} (ok : xs.mapM f = some ys) :
    (ys.flatMap pack).length = xs.length * w := by
  induction xs generalizing ys with
  | nil => cases ok; simp
  | cons x xs ih =>
    rw [List.mapM_cons] at ok
    obtain ⟨y,h,more⟩ := Option.bind_eq_some_iff.mp ok
    obtain ⟨zs,pass,out⟩ := Option.bind_eq_some_iff.mp more
    cases out
    rw [List.flatMap_cons,List.length_append,fixed _ _ h,ih pass,List.length_cons,
      Nat.add_mul,Nat.one_mul,Nat.add_comm]

theorem untouched {f : α → Option β} {xs : List α} {ys : List β} {i j w : Nat}
    {pack : β → List UInt64} (fixed : ∀ x y, f x = some y → (pack y).length = w)
    (error : retire f i xs = ⟨ys,some j⟩) (old : List UInt64) :
    (ys.flatMap pack).length = (j-i)*w ∧
    (writeBack pack (retire f i xs) old).drop ((j-i)*w) = old.drop ((j-i)*w) := by
  obtain ⟨_,_,_,_,pass,_,rfl⟩ := retire_fault.mp error
  have size := packed_size fixed pass
  rw [error,Nat.add_sub_cancel_left]
  exact ⟨size,by simp only [writeBack,← size,List.drop_left]⟩

end Lanes
