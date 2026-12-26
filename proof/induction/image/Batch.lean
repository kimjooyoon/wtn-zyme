import Restored

namespace Portable
open Octets Refine

abbrev Row := List UInt64
abbrev Rows := List Row
abbrev Result := Nat ⊕ List UInt64
abbrev Reply := (Nat × Nat) ⊕ Bytes

def readSeq (get : Bytes → Option (α × Bytes)) : Nat → Bytes → Option (List α × Bytes)
  | 0, bs => some ([],bs)
  | n+1, bs => do
    let (x,t) ← get bs
    let (xs,left) ← readSeq get n t
    return (x::xs,left)

theorem seq_iff {get : Bytes → Option (α × Bytes)} {write : α → Bytes} {fit : α → Prop}
    (one : ∀ {bs x rest}, get bs = some (x,rest) ↔ fit x ∧ bs = write x ++ rest)
    {n : Nat} {bs rest : Bytes} {xs : List α} :
    readSeq get n bs = some (xs,rest) ↔
      xs.length = n ∧ (∀ x ∈ xs, fit x) ∧ bs = xs.flatMap write ++ rest := by
  induction n generalizing bs xs with
  | zero => cases xs <;> simp [readSeq,eq_comm]
  | succ n ih =>
    rw [readSeq]
    constructor
    · intro ok
      obtain ⟨⟨x,t⟩,first,more⟩ := Option.bind_eq_some_iff.mp ok
      obtain ⟨⟨ys,u⟩,last,eq⟩ := Option.bind_eq_some_iff.mp more
      cases eq
      obtain ⟨yes,rfl⟩ := one.mp first
      obtain ⟨len,all,rfl⟩ := ih.mp last
      exact ⟨by simp [len],List.forall_mem_cons.mpr ⟨yes,all⟩,by simp⟩
    · rintro ⟨len,ok,rfl⟩
      cases xs with
      | nil => contradiction
      | cons x xs =>
        obtain ⟨head,tail⟩ := List.forall_mem_cons.mp ok
        have first : get (write x ++ (xs.flatMap write ++ rest)) =
            some (x,xs.flatMap write ++ rest) := one.mpr ⟨head,rfl⟩
        have last : readSeq get n (xs.flatMap write ++ rest) = some (xs,rest) :=
          ih.mpr ⟨Nat.succ.inj len,tail,rfl⟩
        simp [first,last]

def words (xs : Row) : Bytes := xs.flatMap word

theorem words_iff {bs rest : Bytes} {n : Nat} {xs : Row} :
    readSeq readWord n bs = some (xs,rest) ↔ xs.length = n ∧ bs = words xs ++ rest := by
  have one : ∀ {b x t}, readWord b = some (x,t) ↔ True ∧ b = word x ++ t := by
    intro b x t
    simp [read_word]
  rw [seq_iff one]
  simp [words]

theorem words_size (xs : Row) : (words xs).length = xs.length * 8 := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    unfold words at *
    rw [List.flatMap_cons,List.length_append,word_size,ih,List.length_cons]
    omega

def feed (xs : Rows) := xs.flatMap words

theorem rows_iff {n arity : Nat} {bs rest : Bytes} {xs : Rows} :
    readSeq (readSeq readWord arity) n bs = some (xs,rest) ↔
      xs.length = n ∧ (∀ x ∈ xs, x.length = arity) ∧ bs = feed xs ++ rest :=
  seq_iff words_iff

theorem feed_size {xs : Rows} {a : Nat} (ok : ∀ x ∈ xs, x.length = a) :
    (feed xs).length = xs.length * (a * 8) := by
  induction xs with
  | nil => simp [feed]
  | cons x xs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp ok
    change (words x ++ feed xs).length = _
    rw [List.length_append,words_size,head,ih tail,List.length_cons,Nat.add_mul,Nat.one_mul,Nat.add_comm]

theorem feed_injective {xs ys : Rows} {a : Nat} (pos : 0 < a)
    (xok : ∀ x ∈ xs, x.length = a) (yok : ∀ y ∈ ys, y.length = a)
    (eq : feed xs = feed ys) : xs = ys := by
  have size := congrArg List.length eq
  rw [feed_size xok,feed_size yok] at size
  have len := Nat.eq_of_mul_eq_mul_right (Nat.mul_pos pos (by decide : 0 < 8)) size
  have got : readSeq (readSeq readWord a) ys.length (feed ys) = some (xs,[]) :=
    rows_iff.mpr ⟨len,xok,by simp [eq]⟩
  have same : readSeq (readSeq readWord a) ys.length (feed ys) = some (ys,[]) :=
    rows_iff.mpr ⟨rfl,yok,by simp⟩
  exact (Prod.mk.inj (Option.some.inj (got.symm.trans same))).1

def single (k : Kernel) (xs : Row) : Option UInt64 :=
  match answer (k (inputs xs)) with
  | some (.num x) => some x
  | some (.bit b) => some b.toUInt64
  | none => none

theorem single_none {g : Graph} {x : Row} :
    single g.eval x = none ↔ g.eval (inputs x) = none := by
  unfold single
  cases eq : g.eval (inputs x) with
  | none => exact iff_of_true rfl rfl
  | some ys =>
    obtain ⟨v,rfl⟩ := success_shape eq
    cases g.ty <;> simp [answer]

def join : Result → Result → Result
  | .inl i, _ => .inl i
  | .inr _, .inl i => .inl i
  | .inr xs, .inr ys => .inr (xs ++ ys)

def run (k : Kernel) : Nat → Rows → Result
  | _, [] => .inr []
  | i, x::xs =>
    match single k x with
    | none => .inl i
    | some y => join (.inr [y]) (run k (i+1) xs)

theorem join_assoc (a b c : Result) : join (join a b) c = join a (join b c) := by
  cases a <;> cases b <;> cases c <;> simp [join]

theorem run_append (k : Kernel) (xs ys : Rows) (i : Nat) :
    run k i (xs ++ ys) = join (run k i xs) (run k (i+xs.length) ys) := by
  induction xs generalizing i with
  | nil => cases eq : run k i ys <;> simp [run,eq,join]
  | cons x xs ih =>
    rw [List.cons_append,run,run,ih,List.length_cons]
    have off : i+1+xs.length = i+(xs.length+1) := by omega
    rw [off]
    cases single k x with
    | none => rfl
    | some => exact (join_assoc _ _ _).symm

def blocks (k : Kernel) : Nat → List Rows → Result
  | _, [] => .inr []
  | i, xs::rest => join (run k i xs) (blocks k (i+xs.length) rest)

theorem grouped (k : Kernel) (parts : List Rows) (i : Nat) :
    blocks k i parts = run k i parts.flatten := by
  induction parts generalizing i with
  | nil => rfl
  | cons xs ps ih => rw [blocks,ih,List.flatten_cons,run_append]

theorem all_rows {k : Kernel} {xs : Rows} {ys : Row} {i : Nat} :
    run k i xs = .inr ys ↔ xs.mapM (single k) = some ys := by
  induction xs generalizing i ys with
  | nil => simp [run,eq_comm]
  | cons x xs ih =>
    rw [run,List.mapM_cons]
    cases single k x with
    | none => simp
    | some v =>
      cases result : run k (i+1) xs with
      | inr vs => simp [join,(ih.mp result)]
      | inl j =>
        have bad : xs.mapM (single k) = none := by
          cases h : xs.mapM (single k) with
          | none => rfl
          | some zs =>
            have pass := (ih (i := i+1)).mpr h
            rw [result] at pass
            contradiction
        simp [join,bad]

theorem first_error {k : Kernel} {xs : Rows} {i j : Nat} :
    run k i xs = .inl j ↔ ∃ front x tail ys, xs = front ++ x::tail ∧
      front.mapM (single k) = some ys ∧ single k x = none ∧ j = i+front.length := by
  constructor
  · induction xs generalizing i with
    | nil => intro h; contradiction
    | cons x xs ih =>
      rw [run]
      cases one : single k x with
      | none =>
        intro h
        cases h
        exact ⟨[],x,xs,[],rfl,rfl,one,rfl⟩
      | some v =>
        cases rest : run k (i+1) xs with
        | inr => intro h; contradiction
        | inl n =>
          intro h
          cases h
          obtain ⟨front,y,tail,ys,rfl,pass,err,pos⟩ := ih rest
          exact ⟨x::front,y,tail,v::ys,rfl,by simp [List.mapM_cons,one,pass],err,
            by rw [List.length_cons]; omega⟩
  · rintro ⟨front,x,tail,ys,rfl,pass,err,rfl⟩
    rw [run_append,all_rows.mpr pass,run,err]
    rfl

def respond : Result → Reply
  | .inl i => .inl (7,i)
  | .inr xs => .inr (words xs)

def batch (k : Kernel) (a size : Nat) (bs : Bytes) : Reply :=
  let n := bs.length / (a*8)
  if a = 0 ∨ bs.length % (a*8) ≠ 0 then .inl (25,0)
  else if n > 65536 ∨ n*size > 67108864 then .inl (4,n)
  else
    match readSeq (readSeq readWord a) n bs with
    | some (xs,[]) => respond (run k 0 xs)
    | _ => .inl (25,0)

theorem batch_rows {a size : Nat} {xs : Rows} (pos : 0 < a)
    (ok : ∀ x ∈ xs, x.length = a) (rows : xs.length ≤ 65536)
    (work : xs.length * size ≤ 67108864) (k : Kernel) :
    batch k a size (feed xs) = respond (run k 0 xs) := by
  have read : readSeq (readSeq readWord a) xs.length (feed xs) = some (xs,[]) :=
    rows_iff.mpr ⟨rfl,ok,by simp⟩
  have mul := Nat.mul_pos pos (by decide : 0 < 8)
  simp [batch,feed_size ok,Nat.mul_div_cancel _ mul,read,Nat.ne_of_gt pos,
    Nat.not_lt_of_ge rows,Nat.not_lt_of_ge work]

theorem compiled_batch {p : Zyme.Packet} {g : Graph} (ok : Linked p g) (bs : Bytes) :
    batch (job p) p.arity g.code.length bs =
      batch g.eval (Zyme.arity g.nodes) g.code.length bs ∧
    batch (Zyme.invoke p) p.arity g.code.length bs =
      batch g.eval (Zyme.arity g.nodes) g.code.length bs := by
  rw [ok.source,ok.stack,ok.arity]
  exact ⟨rfl,rfl⟩

end Portable
