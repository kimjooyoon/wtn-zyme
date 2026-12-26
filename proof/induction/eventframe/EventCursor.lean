import EventAudit

namespace EventFrame

open Zyme (Packet)
open Lanes (Trace Values Rows lookup dag plan retire prepend)

def shift (i : Nat) (r : Trace Values) : Trace Values :=
  ⟨r.written,r.fault.map (i+·)⟩

def merge (l r : Trace Values) :=
  if l.fault.isSome then l else prepend l.written r

theorem shifted (k : Lanes.Stream) (xs : List Zyme.Inputs) (i : Nat) :
    shift i (retire k 0 xs) = retire k i xs := by
  cases run : retire k 0 xs with
  | mk ys fail =>
    cases fail with
    | none => exact (Lanes.retire_ok.mpr (Lanes.retire_ok.mp run)).symm
    | some j =>
      obtain ⟨pre,x,tail,eq,ok,no,len⟩ := Lanes.retire_fault.mp run
      exact (Lanes.retire_fault.mpr ⟨pre,x,tail,eq,ok,no,by simp [len]⟩).symm

theorem together (k : Lanes.Stream) (xs ys : List Zyme.Inputs) (i : Nat) :
    merge (retire k i xs) (retire k (i+xs.length) ys) = retire k i (xs ++ ys) := by
  cases run : retire k i xs with
  | mk vs fault =>
    cases fault with
    | none => exact (Lanes.write_prefix (Lanes.retire_ok.mp run) i ys).symm
    | some j =>
      obtain ⟨pre,x,tail,eq,ok,no,len⟩ := Lanes.retire_fault.mp run
      exact (Lanes.retire_fault.mpr ⟨pre,x,tail++ys,by simp [eq],ok,no,len⟩).symm

def packetBlock (p : Packet) (xs : Rows) : Trace Values :=
  if p.arity = 0 then
    match dag (plan p) (lookup []) with
    | none => ⟨[],some 0⟩
    | some v => ⟨List.replicate xs.length v,none⟩
  else if xs.length = 64 then Lanes.batch (plan p) 0 [Lanes.load xs] []
  else Lanes.batch (plan p) 0 [] (xs.map lookup)

variable {p : Packet} {xs : Rows} {chunks : List Rows} {i : Nat}

theorem block_eq (ok : uniform p.arity xs) (count : 1 ≤ xs.length) :
    packetBlock p xs = retire (dag (plan p)) 0 (xs.map lookup) := by
  unfold packetBlock
  split
  · rename_i zero
    rw [zero] at ok
    have eq : xs.map lookup = List.replicate xs.length (lookup []) := by
      conv => lhs; rw [empty_inputs ok]
      rw [List.map_replicate]
    rw [eq]
    cases h : dag (plan p) (lookup []) with
    | none =>
      generalize xs.length = n at count ⊢
      cases n with
      | zero => contradiction
      | succ => simp [List.replicate_succ,retire,h]
    | some v => exact (Lanes.retire_ok.mpr (broadcast h xs.length)).symm
  · split
    · rename_i full
      simp [Lanes.batch_eq,Lanes.inputs,Lanes.loaded full]
    · rfl

def scan (p : Packet) : Nat → List Rows → Trace Values
  | _, [] => ⟨[],none⟩
  | pos, block::rest =>
    let next := pos + block.length
    if (gate p next).isSome then ⟨[],none⟩ else
      merge (shift pos (packetBlock p block)) (scan p next rest)

def bounded (chunks : List Rows) := ∀ block ∈ chunks, 1 ≤ block.length ∧ block.length ≤ 64

instance (xs : List Rows) : Decidable (bounded xs) := by unfold bounded; infer_instance

theorem prefix_gate {m n : Nat} (ok : gate p n = none) (pos : 1 ≤ m) (le : m ≤ n) :
    gate p m = none := by
  obtain ⟨width,_,size,budget,ty⟩ := admission.mp ok
  exact admission.mpr ⟨width,pos,Nat.le_trans le size,
    Nat.le_trans (Nat.mul_le_mul_left _ le) budget,ty⟩

theorem aligned (positive : bounded chunks) (ok : uniform p.arity chunks.flatten)
    (limit : gate p (i + chunks.flatten.length) = none) :
    scan p i chunks = retire (dag (plan p)) i (chunks.flatten.map lookup) := by
  induction chunks generalizing i with
  | nil => rfl
  | cons block rest ih =>
    obtain ⟨⟨n,_⟩,more⟩ := List.forall_mem_cons.mp positive
    rw [List.flatten_cons] at ok limit ⊢
    obtain ⟨first,tail⟩ := List.forall_mem_append.mp ok
    rw [List.length_append,← Nat.add_assoc] at limit
    have here := prefix_gate (m := i+block.length) limit (by omega) (by omega)
    simp only [scan,here,Option.isSome_none,Bool.false_eq_true,ite_false,block_eq first n,
      shifted,ih more tail limit,List.map_append]
    simpa only [List.length_map] using
      together (dag (plan p)) (block.map lookup) (rest.flatten.map lookup) i

def wire (p : Packet) (rs : Rows) :=
  if rs.length = 0 ∨ Book.limit < rs.length then Sum.inl (4,rs.length)
  else execute p ⟨[],rs⟩

def recover (p : Packet) (rs : Rows) : Reply → Reply
  | .inl (7,i) => if p.arity = 0 then wire p rs else .inl (7,i)
  | other => other

def streamed (p : Packet) (groups : List Rows) : Reply :=
  let rs := groups.flatten
  if rs.length = 0 ∨ Book.limit < rs.length then .inl (4,rs.length)
  else if (mismatch p.arity rs).isSome then wire p rs
  else recover p rs (checks p rs.length none (close (scan p 0 groups)))

theorem restored (p : Packet) (rs : Rows) :
    recover p rs (normalize p (wire p rs)) = wire p rs := by
  cases h : wire p rs with
  | inr => rfl
  | inl err =>
    obtain ⟨code,i⟩ := err
    by_cases fail : code = 7
    · subst code
      by_cases zero : p.arity = 0 <;> simp [normalize,recover,zero,h]
    · unfold normalize
      split
      · simp_all
      · unfold recover
        split
        · simp_all
        · rfl

theorem stream_eq (positive : bounded chunks) (p : Packet) :
    streamed p chunks = wire p chunks.flatten := by
  have raw : Blocks.rows ⟨[],chunks.flatten⟩ = chunks.flatten := rfl
  have good : Blocks.full ⟨[],chunks.flatten⟩ := by simp [Blocks.full]
  simp only [streamed]
  split
  · rename_i bad
    rw [wire,ite_eq_left bad]
  split
  · rfl
  rename_i w
  have width : mismatch p.arity chunks.flatten = none := by simpa using w
  apply Eq.trans _ (restored p chunks.flatten)
  apply congrArg (recover p chunks.flatten)
  rw [wire,ite_eq_right (by assumption),translated good,reference,raw,width]
  cases limit : gate p chunks.flatten.length with
  | some => simp only [checks,limit]
  | none =>
    rw [aligned positive (exact_width.mp width) (by simpa using limit)]

end EventFrame
