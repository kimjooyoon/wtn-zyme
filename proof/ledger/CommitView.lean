import Held
import Index

namespace Book.CommitView
open Matched Held

abbrev Query := Nat × Nat

def answer (s : State) (claims : List Nat) (q : Query) :=
  (fields (s.balance q.1), page (seek (claims.filterMap (item s q.1)) q.2))

def allowedReads (permit : Nat → Bool) (qs : List Query) :=
  !qs.isEmpty && decide (qs.length ≤ limit) && qs.all (fun q => permit q.1)

def view (compact : Bool) (s : Store) (claims : List Nat) (qs : List Query) :=
  qs.map (answer (if compact then projected s else s.snapshot) claims)

theorem same (compact : Bool) (s : Store) (claims : List Nat) (qs : List Query) :
    view compact s claims qs = view false s claims qs := by
  cases compact
  · rfl
  simp only [view, Bool.false_eq_true, ↓reduceIte]
  apply List.map_congr_left
  intro q _
  unfold answer
  rw [(aligned s).balances, same_page s]

def execute (compact : Bool) (permit : Nat → Bool) (a : Authority) (s : Store)
    (rev es : List Event) (claims : List Nat) (qs : List Query) :=
  if allowedReads permit qs then
    let t := append a s rev es
    if t.2 then (t.1, some (view compact t.1 claims qs)) else (s, none)
  else (s, none)

variable {compact : Bool} {permit : Nat → Bool} {a : Authority} {s : Store}
  {rev es : List Event} {claims : List Nat} {qs : List Query}

theorem denied (q : Query) (mem : q ∈ qs) (no : permit q.1 = false) :
    execute compact permit a s rev es claims qs = (s, none) := by
  have deny : qs.all (fun p => permit p.1) = false := by
    apply Bool.eq_false_iff.mpr
    intro h
    have := List.all_eq_true.mp h q mem
    simp [no] at this
  simp [execute,allowedReads,deny]

theorem atomic_reject (bad : ¬ Ready a s rev es ∨ limit < s.log.length + es.length) :
    execute compact permit a s rev es claims qs = (s, none) := by
  have stop : append a s rev es = (s, false) := by
    by_cases fit : s.log.length + es.length ≤ limit
    · rw [equivalent fit]
      exact reject_batch (bad.resolve_right (Nat.not_lt.mpr fit))
    · simp [append,fit]
  simp [execute,stop]

theorem exact_commit (readable : allowedReads permit qs = true)
    (fit : s.log.length + es.length ≤ limit) (ok : Ready a s rev es) :
    let t := (submit a s rev es).1
    execute compact permit a s rev es claims qs =
    (t, some (qs.map (answer (run s.snapshot es).1 claims))) := by
  have pass : (submit a s rev es).2 = true := by simp [submit,ok]
  have state := (committed pass).2.2.2.1
  simp only [execute,readable,↓reduceIte,equivalent fit,pass]
  rw [same]
  simp [view,state]

theorem stale (pass : (append a s rev es).2 = true) (other : Authority) (next : List Event) :
    let t := (append a s rev es).1
    execute compact permit other t rev next claims qs = (t,none) := by
  have stop := (Matched.once pass other next).2.2.2
  simp [execute,stop]

structure Buffer where
  size : Nat
  actors : Book.Index.Pattern
  cursor : Nat → Nat

def Buffer.push (b : Buffer) (q : Query) : Buffer :=
  ⟨b.size + 1, b.actors.seal b.size q.1, fun i => if i = b.size then q.2 else b.cursor i⟩

def Buffer.get (b : Buffer) (i : Nat) : Query := (b.actors.read i, b.cursor i)

def Buffer.read (b : Buffer) : List Query := (List.range b.size).map b.get

theorem pushed (b : Buffer) (q : Query) :
    (b.push q).read = b.read ++ [q] := by
  have old : (List.range b.size).map (b.push q).get = b.read := by
    apply List.map_congr_left
    intro i hi
    have lt := List.mem_range.mp hi
    simp only [Buffer.get, Buffer.push, Book.Index.sealed_word _ _ (Nat.le_of_lt lt), ite_eq_right (Nat.ne_of_lt lt)]
  have last : (b.push q).get b.size = q := by
    simp [Buffer.get, Buffer.push, Book.Index.sealed_word _ _ (Nat.le_refl _)]
  change (List.range (b.size + 1)).map (b.push q).get = _
  rw [List.range_succ, List.map_append, old, List.map_singleton, last]

theorem restored (b : Buffer) (input : List Query) :
    (input.foldl Buffer.push b).read = b.read ++ input := by
  induction input generalizing b with
  | nil => simp
  | cons q qs ih => simp [ih, pushed]

def empty : Buffer := ⟨0, ⟨0, fun _ => 0⟩, fun _ => 0⟩

theorem replay_exact :
    execute compact permit a s rev es claims (qs.foldl Buffer.push empty).read =
      execute compact permit a s rev es claims qs := by
  rw [restored, show empty.read = [] from rfl, List.nil_append]

def expand {α : Type} (pattern : List α) (n : Nat) :=
  (List.replicate (n / pattern.length) pattern).flatten ++ pattern.take (n % pattern.length)

theorem expanded_size {α : Type} {pattern : List α} (h : 0 < pattern.length) (n : Nat) :
    (expand pattern n).length = n := by
  rw [expand, List.length_append, List.length_take, Nat.min_eq_left (Nat.le_of_lt (Nat.mod_lt n h))]
  have copies (m : Nat) : (List.replicate m pattern).flatten.length = pattern.length * m := by
    induction m with
    | zero => simp
    | succ k ih => simp [List.replicate_succ, ih, Nat.mul_succ, Nat.add_comm]
  rw [copies, Nat.add_comm, Nat.mod_add_div]

theorem streamed {α β : Type} (pattern : List α) (n : Nat) (encode : α → List β) :
    (expand pattern n).flatMap encode =
      (List.replicate (n / pattern.length) (pattern.flatMap encode)).flatten ++
        (pattern.take (n % pattern.length)).flatMap encode := by
  rw [expand, List.flatMap_append]
  congr 1
  generalize n / pattern.length = m
  induction m with
  | zero => simp
  | succ m ih => simp [List.replicate_succ, ih]

theorem checked_prefix {α : Type} (rows : List α) (p : Nat)
    (pos : 0 < p) (bound : p ≤ rows.length)
    (agree : rows.drop p = rows.take (rows.length - p)) (n : Nat) (fit : n ≤ rows.length) :
    expand (rows.take p) n = rows.take n := by
  have plen := List.length_take_of_le bound
  have step (k : Nat) :
      expand (rows.take p) (k + p) = rows.take p ++ expand (rows.take p) k := by
    simp [expand, plen, Nat.add_div_right _ pos, Nat.add_mod_right,
      List.replicate_succ, List.append_assoc]
  induction n using Nat.strongRecOn with
  | ind n ih =>
    by_cases small : n < p
    · simp [expand, plen, Nat.div_eq_of_lt small, Nat.mod_eq_of_lt small,
        List.take_take, Nat.min_eq_left (Nat.le_of_lt small)]
    · have tail : (rows.drop p).take (n - p) = rows.take (n - p) := by
        rw [agree, List.take_take, Nat.min_eq_left (by omega)]
      have head : rows.take p ++ rows.take (n - p) = rows.take n := by
        rw [← tail, ← List.take_add, Nat.add_sub_of_le (by omega)]
      calc
        _ = expand (rows.take p) (n - p + p) := by rw [Nat.sub_add_cancel (by omega)]
        _ = _ := by rw [step, ih (n - p) (by omega) (by omega), head]

theorem checked_view (p : Nat) (pos : 0 < p) (bound : p ≤ qs.length)
    (agree : qs.drop p = qs.take (qs.length - p)) :
    execute compact permit a s rev es claims (expand (qs.take p) qs.length) =
      execute compact permit a s rev es claims qs := by
  rw [checked_prefix qs p pos bound agree qs.length (Nat.le_refl _), List.take_length]

structure Field where
  base : Nat
  stride : Nat
  period : Nat

def Field.atIndex (f : Field) (i : Nat) := (f.base + f.stride * i) % f.period

theorem field_bound (f : Field) (i : Nat)
    (b : f.base ≤ cap) (d : f.stride ≤ cap) (k : i < limit) :
    f.base + f.stride * i < 2^64 := by
  have h := Nat.mul_le_mul d (Nat.le_of_lt k)
  unfold cap limit at *
  omega

def wordDomain (e : Event) : Prop :=
  2 ≤ e.op ∧ e.op ≤ 7 ∧ e.who < limit ∧ e.arg < limit ∧ e.n ≤ cap ∧
    (e.op ≤ 4 → e.arg = 0)

def toWord (e : Event) : Nat :=
  let kind := if e.op ≤ 4 then 0 else e.op - 4
  let lo := if e.op ≤ 4 then e.op else e.arg
  (e.n * 4 + kind) * 4294967296 + e.who * 65536 + lo

def fromWord (x : Nat) : Event :=
  let kind := x / 4294967296 % 4
  let lo := x % 65536
  ⟨if kind = 0 then lo else kind + 4, x / 65536 % 65536,
    if kind = 0 then 0 else lo, x / 17179869184⟩

theorem word_bound (e : Event) (h : wordDomain e) : toWord e < 2^64 := by
  unfold wordDomain cap limit at h
  simp only [toWord]
  split <;> omega

theorem word_exact (e : Event) (h : wordDomain e) : fromWord (toWord e) = e := by
  rcases e with ⟨op, who, arg, n⟩
  simp only [wordDomain, cap, limit] at h
  simp only [fromWord, toWord, Event.mk.injEq]
  by_cases lo : op ≤ 4 <;> simp only [lo, ite_true, ite_false] <;> split <;> omega

theorem words_exact (h : ∀ e ∈ es, wordDomain e) : (es.map toWord).map fromWord = es := by
  calc
    _ = es.map (fromWord ∘ toWord) := List.map_map
    _ = es.map id := List.map_congr_left fun e he => word_exact e (h e he)
    _ = es := List.map_id _

structure Slot where
  op : Nat
  who : Field
  arg : Field
  amount : Field

structure Writes where
  head : List Event
  width : Nat
  positive : 0 < width
  slots : Fin width → Slot

def Writes.atIndex (w : Writes) (i : Nat) : Event :=
  if h : i < w.head.length then w.head[i]
  else
    let j := i - w.head.length
    let slot := w.slots ⟨j % w.width, Nat.mod_lt _ w.positive⟩
    let k := j / w.width
    ⟨slot.op, slot.who.atIndex k, slot.arg.atIndex k, slot.amount.atIndex k⟩

def Writes.check (w : Writes) (i : Nat) : List Event → Bool
  | [] => true
  | e :: tail => decide (w.atIndex i = e) && w.check (i+1) tail

def Writes.fold {α : Type} (w : Writes) (step : α → Event → α) (x : α) (i : Nat) : Nat → α
  | 0 => x
  | n + 1 => w.fold step (step x (w.atIndex i)) (i + 1) n

theorem checked_fold {α : Type} (w : Writes) (step : α → Event → α) (x : α) (i : Nat)
    (ok : w.check i es = true) : w.fold step x i es.length = es.foldl step x := by
  induction es generalizing x i with
  | nil => rfl
  | cons e es ih =>
    simp only [Writes.check, Bool.and_eq_true, decide_eq_true_eq] at ok
    simp only [List.length_cons, Writes.fold, ok.1, List.foldl_cons]
    exact ih _ _ ok.2

def Writes.emit (w : Writes) (n : Nat) := w.fold (fun xs e => xs ++ [e]) [] 0 n

theorem checked_writes (w : Writes) (ok : w.check 0 es = true) : w.emit es.length = es := by
  have app (xs : List Event) : es.foldl (fun ys e => ys ++ [e]) xs = xs ++ es := by
    clear ok
    induction es generalizing xs with
    | nil => simp
    | cons e es ih => simp [ih, List.append_assoc]
  rw [Writes.emit, checked_fold w _ _ _ ok, app, List.nil_append]

theorem checked_commit (w : Writes) (ok : w.check 0 es = true) (p : Nat)
    (pos : 0 < p) (bound : p ≤ qs.length)
    (agree : qs.drop p = qs.take (qs.length - p)) :
    execute compact permit a s rev (w.emit es.length) claims (expand (qs.take p) qs.length) =
      execute compact permit a s rev es claims qs := by
  rw [checked_writes w ok, checked_view p pos bound agree]

variable {cycle : List Query} {total : Nat}

theorem cycle_members (pos : 0 < cycle.length) (fit : cycle.length ≤ total) (q : Query) :
    q ∈ expand cycle total ↔ q ∈ cycle := by
  rw [expand, List.mem_append, List.mem_flatten]
  constructor
  · rintro (⟨l, h, m⟩ | h)
    · exact (List.mem_replicate.mp h).2 ▸ m
    · exact List.mem_of_mem_take h
  · intro h
    exact Or.inl ⟨cycle, List.mem_replicate.mpr ⟨Nat.ne_of_gt (Nat.div_pos fit pos), rfl⟩, h⟩

theorem cycle_permit (pos : 0 < cycle.length) (fit : cycle.length ≤ total) (cap : total ≤ limit) :
    allowedReads permit (expand cycle total) = cycle.all (fun q => permit q.1) := by
  have used : (expand cycle total).isEmpty = false := by
    have h := expanded_size pos total
    generalize expand cycle total = xs at h ⊢
    cases xs with
    | nil => simp at h; omega
    | cons => rfl
  simp only [allowedReads, used, expanded_size pos, decide_eq_true cap, Bool.not_false,
    Bool.true_and]
  apply Bool.eq_iff_iff.mpr
  simp only [List.all_eq_true, cycle_members pos fit]

def program (bound : Bool) (permit : Nat → Bool) (a : Authority) (s : Store)
    (rev : List Event) (w : Writes) (n : Nat) (claims : List Nat) (cycle : List Query) (total : Nat) :=
  if bound && cycle.all (fun q => permit q.1) then
    let t := append a s rev (w.emit n)
    if t.2 then (t.1, some (view true t.1 claims (expand cycle total))) else (s, none)
  else (s, none)

theorem unbound (w : Writes) (n : Nat) :
    program false permit a s rev w n claims cycle total = (s,none) := by simp [program]

theorem program_view (w : Writes) (n : Nat)
    (pos : 0 < cycle.length) (fit : cycle.length ≤ total) (cap : total ≤ limit) :
    program true permit a s rev w n claims cycle total =
      execute true permit a s rev (w.emit n) claims (expand cycle total) := by
  simp only [program, Bool.true_and, execute, cycle_permit pos fit cap]

theorem program_exact (w : Writes) (ok : w.check 0 es = true) (p : Nat)
    (pos : 0 < p) (bound : p ≤ qs.length) (cap : qs.length ≤ limit)
    (agree : qs.drop p = qs.take (qs.length - p)) :
    program true permit a s rev w es.length claims (qs.take p) qs.length =
      execute false permit a s rev es claims qs := by
  have hp := List.length_take_of_le bound
  rw [program_view w _ (by omega) (by omega) cap, checked_commit w ok p pos bound agree]
  simp only [execute, same true]

theorem program_reject (w : Writes) (n : Nat) (pos : 0 < cycle.length)
    (fit : cycle.length ≤ total) (cap : total ≤ limit)
    (bad : ¬ Ready a s rev (w.emit n) ∨ limit < s.log.length + (w.emit n).length) :
    program true permit a s rev w n claims cycle total = (s,none) := by
  rw [program_view w n pos fit cap]
  exact atomic_reject bad

theorem program_stale (pass : (append a s rev es).2 = true) (other : Authority)
    (w : Writes) (n : Nat) (pos : 0 < cycle.length) (fit : cycle.length ≤ total) (cap : total ≤ limit) :
    let t := (append a s rev es).1
    program true permit other t rev w n claims cycle total = (t,none) := by
  dsimp only
  rw [program_view w n pos fit cap]
  exact stale pass other _

abbrev Attempt := Authority × List Event × List Event

def attempts (s : Store) : List Attempt → Store
  | [] => s
  | (writer, version, rows) :: rest => attempts (append writer s version rows).1 rest

theorem attempts_extend (xs : List Attempt) (s : Store) :
    s.log.length ≤ (attempts s xs).log.length := by
  induction xs generalizing s with
  | nil => exact Nat.le_refl _
  | cons item rest ih =>
    obtain ⟨writer, version, rows⟩ := item
    rw [attempts]
    apply Nat.le_trans _ (ih _)
    unfold Matched.append
    split <;> simp

theorem program_after_writes (pass : (append a s rev es).2 = true)
    (xs : List Attempt) (other : Authority) (bound : Bool) (w : Writes) (n : Nat) :
    let t := attempts (append a s rev es).1 xs
    program bound permit other t rev w n claims cycle total = (t,none) := by
  have grew : rev.length < (append a s rev es).1.log.length := by
    unfold Matched.append at pass ⊢
    split
    · next h =>
      obtain ⟨r, ne, _⟩ := h.2
      simp [r, List.length_pos_iff, ne]
    · split at pass <;> simp_all
  let t := attempts (append a s rev es).1 xs
  have older : rev.length < t.log.length := Nat.lt_of_lt_of_le grew (attempts_extend xs _)
  have bad : ¬ admit other t rev (w.emit n) :=
    fun h => (Nat.ne_of_lt older) (congrArg List.length h.1)
  have stop : append other t rev (w.emit n) = (t,false) := by simp [Matched.append,bad]
  change program bound permit other t rev w n claims cycle total = (t,none)
  simp [program, stop]

end Book.CommitView
