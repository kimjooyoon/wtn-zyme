import EventShape

namespace EventFrame

open Lanes (Rows Row Values load lookup plan dag job)
open Zyme (Packet)

abbrev Reply := Fault ⊕ List Book.Event

structure Blocks where
  groups : List Rows
  tail : Rows

def Blocks.rows (b : Blocks) := b.groups.flatten ++ b.tail
def Blocks.full (b : Blocks) := ∀ block ∈ b.groups, block.length = 64

instance (b : Blocks) : Decidable b.full := by unfold Blocks.full; infer_instance

def uniform (width : Nat) (rows : Rows) := ∀ row ∈ rows, row.length = width

instance (w : Nat) (rs : Rows) : Decidable (uniform w rs) := by unfold uniform; infer_instance

def mismatch (width : Nat) (rows : Rows) := rows.findIdx? fun row => row.length != width

def unpack (w : Nat) : Nat → Row → Rows
  | 0, _ => []
  | n+1, words => words.take w :: unpack w n (words.drop w)

def close : Lanes.Trace Values → Reply
  | ⟨_,some i⟩ => .inl (7,i)
  | ⟨vs,none⟩ =>
    match vs.mapM event with
    | some es => .inr es
    | none => .inl (27,0)

def fill (p : Packet) (count : Nat) : Reply :=
  match AffineDAG.indexed (lookup []) 0 {} (plan p) with
  | .error i => .inl (7,i)
  | .ok t => close ⟨List.replicate count t.outputs.reverse,none⟩

def body (p : Packet) (b : Blocks) :=
  if p.arity = 0 then fill p b.rows.length else
    close (Lanes.batch (plan p) 0 (b.groups.map load) (b.tail.map lookup))

def checks (p : Packet) (n : Nat) (arity : Option Nat) (output : Reply) : Reply :=
  match gate p n with
  | some err => .inl err
  | none =>
    match arity with
    | some i => .inl (25,i)
    | none => output

def execute (p : Packet) (b : Blocks) :=
  checks p b.rows.length (mismatch p.arity b.rows) (body p b)

def refill : List Rows → Rows → Blocks
  | [], xs => ⟨[],xs⟩
  | block::blocks, xs =>
    let rest := refill blocks (xs.drop block.length)
    ⟨xs.take block.length :: rest.groups,rest.tail⟩

def packed (p : Packet) (width : Nat) (b : Blocks) :=
  let rows := unpack width b.rows.length b.rows.flatten
  checks p b.rows.length (if width = p.arity then none else some 0) (body p (refill b.groups rows))

def reference (p : Packet) (k : Lanes.Stream) (xs : Rows) :=
  checks p xs.length (mismatch p.arity xs) (close (Lanes.retire k 0 (xs.map lookup)))

def normalize (p : Packet) : Reply → Reply
  | .inl (7,i) => .inl (7,if p.arity = 0 then 0 else i)
  | other => other

variable {p : Packet} {b : Blocks} {w : Nat} {xs : Rows}

theorem matrix (width : uniform w xs) :
    xs.flatten.length = xs.length * w ∧ unpack w xs.length xs.flatten = xs := by
  induction xs with
  | nil => simp [unpack]
  | cons row rest ih =>
    obtain ⟨h,all⟩ := List.forall_mem_cons.mp width
    obtain ⟨size,ok⟩ := ih all
    rw [List.flatten_cons,List.length_append,List.length_cons,unpack,Nat.succ_mul]
    have take : (row ++ rest.flatten).take w = row := by rw [← h,List.take_left]
    have drop : (row ++ rest.flatten).drop w = rest.flatten := by rw [← h,List.drop_left]
    exact ⟨by omega,by rw [take,drop,ok]⟩

theorem exact_width : mismatch w xs = none ↔ uniform w xs := by
  simp [mismatch,uniform,List.findIdx?_eq_none_iff]

theorem rectangular (width : uniform w xs) (nonempty : xs ≠ []) (k : Nat) :
    mismatch k xs = if w = k then none else some 0 := by
  split
  · rename_i eq
    subst k
    exact exact_width.mpr width
  · cases xs with
    | nil => contradiction
    | cons row rest =>
      have yes := (List.forall_mem_cons.mp width).1
      simp [mismatch,List.findIdx?_cons, *]

theorem refill_eq (b : Blocks) : refill b.groups b.rows = b := by
  obtain ⟨groups,tail⟩ := b
  induction groups with
  | nil => rfl
  | cons block rest ih =>
    simp only [Blocks.rows] at ih ⊢
    simp only [List.flatten_cons,List.append_assoc,refill,List.drop_left,List.take_left,ih]

theorem direct (width : uniform w b.rows) (nonempty : b.rows ≠ []) (p : Packet) :
    packed p w b = execute p b := by
  simp only [packed,(matrix width).2,refill_eq,execute,rectangular width nonempty]

theorem empty_inputs (ok : uniform 0 xs) : xs = List.replicate xs.length [] := by
  apply List.eq_replicate_of_mem
  exact fun x mem => List.length_eq_zero_iff.mp (ok x mem)

theorem broadcast {α β : Type} {k : α → Option β} {x : α} {y : β}
    (ok : k x = some y) (n : Nat) : (List.replicate n x).mapM k = some (List.replicate n y) := by
  induction n with
  | zero => rfl
  | succ n ih => simp [List.replicate_succ,List.mapM_cons,ok,ih]

theorem zero_eq (zero : p.arity = 0) (valid : uniform p.arity xs) (count : 1 ≤ xs.length) :
    normalize p (fill p xs.length) =
      close (Lanes.retire (dag (plan p)) 0 (xs.map lookup)) := by
  rw [zero] at valid
  have inputs : xs.map lookup = List.replicate xs.length (lookup []) := by
    conv => lhs; rw [empty_inputs valid]
    rw [List.map_replicate]
  rw [inputs,fill]
  have eq : dag (plan p) (lookup []) =
      (AffineDAG.indexed (lookup []) 0 {} (plan p)).toOption.map (fun t => t.outputs.reverse) := by
    rw [AffineDAG.forget]
    rfl
  cases run : AffineDAG.indexed (lookup []) 0 {} (plan p) with
  | error i =>
    rw [run] at eq
    have bad : dag (plan p) (lookup []) = none := eq
    generalize xs.length = n at count ⊢
    cases n with
    | zero => contradiction
    | succ n => simp [List.replicate_succ,Lanes.retire,bad,close,normalize,zero]
  | ok t =>
    rw [run] at eq
    have out : dag (plan p) (lookup []) = some t.outputs.reverse := eq
    rw [Lanes.retire_ok.mpr (broadcast out xs.length)]
    simp only [close]
    cases (List.replicate xs.length t.outputs.reverse).mapM event <;> rfl

theorem batch_eq (good : b.full) (p : Packet) :
    Lanes.batch (plan p) 0 (b.groups.map load) (b.tail.map lookup) =
      Lanes.retire (dag (plan p)) 0 (b.rows.map lookup) := by
  rw [Lanes.batch_eq,Lanes.loaded_all good]
  rfl

theorem kept (pos : p.arity ≠ 0) (r : Reply) : normalize p r = r := by
  unfold normalize
  split <;> simp [pos]

theorem guarded (p : Packet) (n : Nat) (err : Fault) (rejected : gate p n = some err) :
    normalize p (.inl err) = .inl err := by
  unfold gate at rejected
  split at rejected
  · cases rejected; rfl
  split at rejected
  · cases rejected; rfl
  obtain ⟨_,_,rfl⟩ := Option.map_eq_some_iff.mp rejected
  rfl

theorem translated (good : b.full) (p : Packet) :
    normalize p (execute p b) = reference p (dag (plan p)) b.rows := by
  unfold execute reference checks
  cases g : gate p b.rows.length with
  | some err => exact guarded p _ _ g
  | none =>
    cases m : mismatch p.arity b.rows with
    | some i => rfl
    | none =>
      change normalize p (body p b) = close _
      rw [body]
      split
      · rename_i zero
        exact zero_eq zero (exact_width.mp m) (admission.mp g).2.1
      · rename_i pos
        rw [kept pos,batch_eq good]

theorem equivalence (cert : Zyme.check p = some ()) (good : b.full) :
    normalize p (execute p b) = reference p (job p) b.rows ∧
    normalize p (execute p b) = reference p (Zyme.invoke p) b.rows := by
  obtain ⟨src,bytes⟩ := Lanes.implemented cert (Lanes.valid cert).parsed
  rw [src,bytes,translated good]
  exact ⟨rfl,rfl⟩

theorem packed_equivalence (cert : Zyme.check p = some ()) (good : b.full)
    (width : uniform w b.rows) (nonempty : b.rows ≠ []) :
    packed p w b = execute p b ∧
    normalize p (packed p w b) = reference p (job p) b.rows ∧
    normalize p (packed p w b) = reference p (Zyme.invoke p) b.rows ∧
    unpack w b.rows.length b.rows.flatten = b.rows := by
  rw [direct width nonempty]
  obtain ⟨a,d⟩ := equivalence cert good
  exact ⟨rfl,a,d,(matrix width).2⟩

end EventFrame
