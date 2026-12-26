import TapeColumns

namespace TapeProof
open Book (Event Row run after allowed State)
open Octets (Bytes)

def stride (m : Nat) := (select m widths).sum

theorem bounded_stride {m : Nat} (ok : legal m) : 0 < stride m ∧ stride m ≤ 52 := by
  have smaller (ns : List Nat) (mask : Nat) : (select mask ns).sum ≤ ns.sum := by
    induction ns generalizing mask with
    | nil => exact Nat.le_refl _
    | cons n ns ih =>
      have tail := ih (mask / 2)
      simp only [select,List.sum_cons]
      split
      · rw [List.sum_cons]
        exact Nat.add_le_add_left tail n
      · omega
  refine ⟨?_,smaller widths m⟩
  unfold stride widths
  rw [select]
  simp only [ok.1,↓reduceIte,List.sum_cons]
  omega

theorem cutoff {m : Nat} {before rest : List Row} {r : Row}
    (h : ∀ x ∈ before ++ r :: rest, Fit widths x) {skip : Nat} (short : skip < stride m) :
    let cut := before.length * stride m + skip
    cut / stride m = before.length ∧
      (emit m (before ++ r :: rest)).take cut =
        emit m before ++ (pack (select m widths) (select m r)).take skip := by
  dsimp only
  constructor
  · rw [Nat.mul_comm,Nat.mul_add_div (by omega),Nat.div_eq_of_lt short,Nat.add_zero]
  · have prior := (exact_columns m (rows := before) (fun x hx =>
      h x (List.mem_append_left _ hx))).1
    have here := packed_size (selection (h r (by simp)) m)
    have parts : emit m (before ++ r :: rest) =
        emit m before ++ (pack (select m widths) (select m r) ++ emit m rest) := by
      simp [emit]
    rw [parts,List.take_append,List.take_of_length_le (by unfold stride; omega),
      show before.length * stride m + skip - (emit m before).length = skip by unfold stride; omega,
      List.take_append_of_le_length (by rw [here]; exact Nat.le_of_lt short)]

theorem select_none (xs : List Nat) : select 0 xs = [] := by
  induction xs <;> simp_all [select]

theorem status_byte (b : Bool) (xs : Row) :
    pack (select 1 widths) (select 1 (b.toNat :: xs)) = [if b then 1 else 0] := by
  have row : select 1 (b.toNat :: xs) = [b.toNat] := by
    simp only [select,show 1 / 2 = 0 by decide,select_none]
    rfl
  rw [row]
  cases b <;> rfl

def status (s : State) : List Event → Bytes
  | [] => []
  | e::es => (if allowed s e then 1 else 0) :: status (after s e) es

theorem status_run (s : State) (es : List Event) :
    emit 1 (run s es).2 = status s es := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    rw [Book.run_cons,status]
    change pack (select 1 widths) (select 1 (Book.step s e).2) ++
      emit 1 (run (after s e) es).2 = _
    rw [ih]
    by_cases h : allowed s e = true
    · rw [(Book.accepted h).2,ite_eq_left h]
      exact congrArg (· ++ status (after s e) es) (status_byte true _)
    · rw [(Book.failed_iff s e).mpr (by simpa using h),ite_eq_right h]
      rfl

theorem read_status (s : State) (es : List Event) :
    emit 1 (es.map (Book.Streaming.inspect s)) =
      es.map (fun e => if e.op ≤ 1 ∧ allowed s e then 1 else 0) := by
  induction es with
  | nil => rfl
  | cons e es ih =>
    rw [List.map_cons,List.map_cons]
    change pack (select 1 widths) (select 1 (Book.Streaming.inspect s e)) ++
      emit 1 (es.map (Book.Streaming.inspect s)) = _
    rw [ih]
    unfold Book.Streaming.inspect
    split <;> rfl

end TapeProof
