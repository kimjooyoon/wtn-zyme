import Buffer

namespace Adaptive.Feedback

open Book Scan

abbrev Handler (S : Type) := S → Entry → S × Option Fault

structure Report (S : Type) where
  effect : S
  trace : Trace
  deriving DecidableEq

structure Config where
  width : Nat
  mask : Nat
  view : Nat

def Config.reply (p : Config) := if p.view % 2 = 1 then 8 else 11

def roles : Zyme.Rows → Bool
  | [9,_,0] :: tail => tail.all (fun r => match r with | [0,_,0] => true | _ => false)
  | _ => false

def Config.valid (p : Config) (q : Zyme.Packet) (seed : Row) :=
  1 ≤ p.width ∧ p.width ≤ 64 ∧ seed.length ≤ 64 ∧ 1 ≤ p.mask ∧ p.mask < 256 ∧
  p.view < 4 ∧ q.arity ≤ p.width + seed.length + p.reply ∧
  q.roots.length = seed.length + 5 ∧ roles q.roots = true

instance (p : Config) (q : Zyme.Packet) (seed : Row) : Decidable (p.valid q seed) := by
  unfold Config.valid
  infer_instance

def load (nodes width idx : Nat) (x : Input) : Input :=
  if idx ≥ limit ∨ (idx+1) * nodes > 16777216 then .inl (4,idx)
  else match x with
    | .inl f => .inl f
    | .inr row => if row.length = width then .inr row else .inl (25,idx)

def signal (view : Nat) (handler : Handler S) (s : S) (a : Entry) :=
  if view < 2 then handler s a else (s,none)

def save (view : Nat) (a : Entry) (stack : List Entry) :=
  if view < 2 then a :: stack else stack

def prepend (calls : List Entry) (r : Report S) : Report S :=
  ⟨r.effect,⟨r.trace.pulls+1,calls ++ r.trace.attempts,r.trace.verdict⟩⟩

def surround (i : Nat) (stack : List Entry) (r : Report S) : Report S :=
  ⟨r.effect,attach i stack r.trace⟩

def finish (c : Control Row) (emitted : Nat) : Fault ⊕ Summary :=
  if c.index = 0 then .inl (4,0) else .inr ⟨c.user,c.last,c.index,emitted⟩

def spec (nodes : Nat) (p : Config) (k : Kernel) (engine : Engine D)
    (handler : Handler S) (d : D) (c : Control Row) (emitted : Nat) (s : S) :
    List Input → Report S
  | [] => ⟨s,⟨0,[],finish c emitted⟩⟩
  | x :: rest =>
    match load nodes p.width c.index x with
    | .inl f => ⟨s,⟨1,[],.inl f⟩⟩
    | .inr row =>
      match policy k p.mask c.user c.last row with
      | .inl code => ⟨s,⟨1,[],.inl (code,c.index)⟩⟩
      | .inr none => prepend [] (spec nodes p k engine handler d c.skip emitted s rest)
      | .inr (some (e,u)) =>
        let (db,r) := engine d e
        let a : Entry := ⟨c.index,e,r⟩
        let call := signal p.view handler s a
        let tail := match call.2 with
          | some f => ⟨call.1,⟨0,[],.inl f⟩⟩
          | none => spec nodes p k engine handler db (c.receive u r) (emitted+1) call.1 rest
        prepend (if p.view < 2 then [a] else []) tail

def advance (width : Nat) (c : Control Row) (buf next r : Row) : Control Row :=
  ⟨if r.head? = some 0 then (buf.drop width).take c.user.length else next,r,c.index+1⟩

def loop (q : Zyme.Packet) (p : Config) (engine : Engine D) (handler : Handler S)
    (d : D) (c : Control Row) (emitted : Nat) (s : S) (buf : Row) (stack : List Entry) :
    List Input → Report S
  | [] => ⟨s,⟨c.index,stack.reverse,finish c emitted⟩⟩
  | x :: rest =>
    match load q.code.length p.width c.index x with
    | .inl f => ⟨s,⟨c.index+1,stack.reverse,.inl f⟩⟩
    | .inr row =>
      let args := fill buf row c.user c.last
      let result := Zyme.meaning q (read (args.take q.arity))
      match choose p.mask c.user.length result with
      | .inl code => ⟨s,⟨c.index+1,stack.reverse,.inl (code,c.index)⟩⟩
      | .inr none => loop q p engine handler d c.skip emitted s args stack rest
      | .inr (some (e,u)) =>
        let (db,r) := engine d e
        let next := advance p.width c args u r
        let a : Entry := ⟨c.index,e,r⟩
        let stack' := save p.view a stack
        let call := signal p.view handler s a
        match call.2 with
        | some f => ⟨call.1,⟨c.index+1,stack'.reverse,.inl f⟩⟩
        | none => loop q p engine handler db next (emitted+1) call.1 args stack' rest

theorem loaded {nodes width idx : Nat} {x : Input} {row : Row}
    (h : load nodes width idx x = .inr row) : row.length = width := by
  unfold load at h
  split at h <;> try contradiction
  split at h <;> try contradiction
  split at h <;> try contradiction
  cases h
  assumption

theorem rollback (width : Nat) (c : Control Row) (buf input next r : Row)
    (size : input.length = width) :
    advance width c (fill buf input c.user c.last) next r = c.receive next r := by
  rw [← size,advance,restore]
  rfl

theorem skipped (idx : Nat) (stack : List Entry) (r : Report S) :
    surround idx stack (prepend [] r) = surround (idx+1) stack r := by
  simp [surround,attach,prepend,Nat.add_comm,Nat.add_left_comm]

theorem published (view idx : Nat) (a : Entry) (stack : List Entry) (r : Report S) :
    surround idx stack (prepend (if view < 2 then [a] else []) r) =
      surround (idx+1) (save view a stack) r := by
  by_cases h : view < 2
  · simp [surround,attach,prepend,save,h,Nat.add_comm,Nat.add_left_comm]
  · simp [save,h,skipped]

end Adaptive.Feedback
