import Refine

namespace Adaptive.Feedback

open Book

abbrev capacity := 139

def store (buf : Row) (offset : Nat) (cells : Row) : Row :=
  buf.take offset ++ cells ++ buf.drop (offset + cells.length)

def fill (buf input user last : Row) : Row :=
  let a := store buf 0 input
  let b := store a input.length user
  store b (input.length + user.length) last

def clean (n : Nat) (buf : Row) := buf.drop n = List.replicate (capacity-n) 0

def Ready (width reply : Nat) (c : Control Row) (buf : Row) :=
  width ≤ 64 ∧ c.user.length ≤ 64 ∧ reply ≤ 11 ∧ c.last.length ≤ reply ∧
  buf.length = capacity ∧ clean (width + c.user.length + c.last.length) buf

def blank : Row := List.replicate capacity 0

def read (args : Row) : Zyme.Inputs := fun i => UInt64.ofNat (args[i.toNat]?.getD 0)

theorem initial {width reply : Nat} {seed : Row} (hw : width ≤ 64) (hs : seed.length ≤ 64)
    (hr : reply ≤ 11) : Ready width reply ⟨seed,[],0⟩ blank := by
  exact ⟨hw,hs,hr,Nat.zero_le _,List.length_replicate,List.drop_replicate⟩

theorem segment (xs ys buf : Row) :
    store (xs ++ buf.drop xs.length) xs.length ys =
      (xs ++ ys) ++ buf.drop (xs ++ ys).length := by
  rw [store,List.take_left,List.drop_append,List.drop_eq_nil_of_le (by omega),
    List.nil_append,Nat.add_sub_cancel_left,List.drop_drop,List.length_append]

theorem layout (buf input user last : Row) :
    fill buf input user last =
      (input ++ user ++ last) ++ buf.drop (input ++ user ++ last).length := by
  have first : store buf 0 input = input ++ buf.drop input.length := by simp [store]
  rw [fill,first,segment,← List.length_append,segment]

theorem restore (buf input user last : Row) :
    ((fill buf input user last).drop input.length).take user.length = user := by
  rw [layout]
  simp only [List.append_assoc,List.drop_left,List.take_left]

theorem extend {m n : Nat} {buf : Row} (h : clean m buf) (le : m ≤ n) : clean n buf := by
  have rest := congrArg (List.drop (n-m)) h
  rw [List.drop_drop,Nat.add_sub_of_le le,List.drop_replicate] at rest
  rw [clean,rest,show capacity - m - (n-m) = capacity - n by omega]

theorem refreshed {width reply : Nat} {c : Control Row} {buf input : Row}
    (h : Ready width reply c buf) (size : input.length = width) :
    Ready width reply c (fill buf input c.user c.last) := by
  obtain ⟨hw,hu,hr,hl,len,tail⟩ := h
  have total : (input ++ c.user ++ c.last).length = width + c.user.length + c.last.length := by
    simp [size,Nat.add_assoc]
  refine ⟨hw,hu,hr,hl,?_,?_⟩
  · rw [layout,List.length_append,List.length_drop,len,total]
    unfold capacity
    omega
  · rw [clean,layout,List.drop_left' total,total]
    exact tail

theorem result_size {mask size : Nat} {out : Zyme.Result} {e : Event} {next : Row}
    (h : choose mask size out = .inr (some (e,next))) : next.length = size := by
  unfold choose at h
  split at h <;> try contradiction
  split at h
  · cases h
  dsimp only at h
  split at h <;> try contradiction
  rename_i op who arg n shape
  split at h <;> try contradiction
  cases h
  have enough := congrArg List.length shape
  simp only [List.length_drop,List.length_cons,List.length_nil] at enough
  rw [List.length_take,Nat.min_eq_left (by omega)]

theorem updated {width reply : Nat} {c : Control Row} {buf r next : Row}
    (h : Ready width reply c buf) (size : next.length = c.user.length)
    (len : r.length = reply) : Ready width reply (c.receive next r) buf := by
  have user : (c.receive next r).user.length = c.user.length := by
    simp only [Control.receive]
    split <;> first | rfl | exact size
  obtain ⟨hw,hu,hr,hl,hb,tail⟩ := h
  unfold Ready
  rw [user]
  exact ⟨hw,hu,hr,Nat.le_of_eq len,hb,extend tail (by change _ ≤ width + c.user.length + r.length; omega)⟩

theorem padded (xs : Row) (n : Nat) : read (xs ++ List.replicate n 0) = read xs := by
  funext i
  by_cases h : i.toNat < xs.length
  · simp [read,List.getElem?_append_left h]
  · have le := Nat.le_of_not_gt h
    rw [read,read,List.getElem?_append_right le,List.getElem?_eq_none le,List.getElem?_replicate]
    split <;> rfl

theorem ports_eq {width reply : Nat} {c : Control Row} {buf input : Row}
    (h : Ready width reply c buf) (size : input.length = width) :
    read (fill buf input c.user c.last) = ports c.user c.last input := by
  have tail := h.2.2.2.2.2
  unfold clean at tail
  rw [layout,List.length_append,List.length_append,size,tail,padded]
  rfl

open Zyme

def raiseSlot (n : Nat) : Node → Nat
  | .slot i => max n (i.toNat + 1)
  | _ => n

theorem grows (code : List Node) (n : Nat) : n ≤ code.foldl raiseSlot n := by
  induction code generalizing n with
  | nil => exact Nat.le_refl _
  | cons x xs ih =>
    rw [List.foldl_cons]
    exact Nat.le_trans (by cases x <;> simp [raiseSlot] <;> omega) (ih _)

theorem slot_bound {code : List Node} {i : UInt8} (h : .slot i ∈ code) (n : Nat) :
    i.toNat < code.foldl raiseSlot n := by
  induction code generalizing n with
  | nil => contradiction
  | cons x xs ih =>
    rw [List.foldl_cons]
    rcases List.mem_cons.mp h with rfl|h
    · exact Nat.lt_of_lt_of_le (by simp [raiseSlot]; omega) (grows xs _)
    · exact ih h _

theorem local_eval {code : List Node} {ρ π : Inputs}
    (same : ∀ i : UInt8, .slot i ∈ code → ρ i = π i) (s : Zyme.State UInt64) :
    code.foldlM (node (strict ρ)) s = code.foldlM (node (strict π)) s := by
  induction code generalizing s with
  | nil => rfl
  | cons x xs ih =>
    have step : node (strict ρ) s x = node (strict π) s x := by
      cases x with
      | slot i => simp [node,strict,same i (List.mem_cons_self ..)]
      | _ => rfl
    rw [List.foldlM_cons,List.foldlM_cons,step]
    cases node (strict π) s x with
    | none => rfl
    | some t => exact ih (fun i h => same i (List.mem_cons_of_mem _ h)) t

theorem slice {q : Packet} (valid : check q = some ()) (buf : Row) :
    meaning q (read (buf.take q.arity)) = meaning q (read buf) := by
  obtain ⟨_,_,nodes,_,_,parsed,_,_,_,arity,_,_,_⟩ := check_sound q valid
  have agree : ∀ i : UInt8, .slot i ∈ nodes → read (buf.take q.arity) i = read buf i := by
    intro i h
    have lt : i.toNat < q.arity := by
      rw [← arity]
      exact slot_bound h 0
    simp [read,lt]
  simp only [meaning,parsed,Option.bind_eq_bind,Option.bind_some,evalDag,local_eval agree]

theorem apply_eq {q : Packet} (valid : check q = some ()) {width reply : Nat}
    {c : Control Row} {buf input : Row} (h : Ready width reply c buf)
    (size : input.length = width) (mask : Nat) :
    choose mask c.user.length
      (meaning q (read ((fill buf input c.user c.last).take q.arity))) =
      policy (meaning q) mask c.user c.last input := by
  rw [slice valid,ports_eq h size]
  rfl

end Adaptive.Feedback
