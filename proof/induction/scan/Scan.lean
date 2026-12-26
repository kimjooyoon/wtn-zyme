import Evidence

namespace Adaptive.Scan

open Book

abbrev Input := Fault ⊕ Row
abbrev Sink := Entry → Option Fault

def Fits : Input → Prop
  | .inl _ => True
  | .inr row => ∀ x ∈ row, x < UInt64.size

instance (i : Input) : Decidable (Fits i) := by
  cases i <;> unfold Fits <;> infer_instance

structure Summary where
  user : Row
  last : Row
  consumed : Nat
  emitted : Nat
  deriving DecidableEq

structure Trace where
  pulls : Nat
  attempts : List Entry
  verdict : Fault ⊕ Summary
  deriving DecidableEq

def attach (idx : Nat) (stack : List Entry) (t : Trace) : Trace :=
  ⟨idx + t.pulls,stack.reverse ++ t.attempts,t.verdict⟩

def pull (t : Trace) : Trace := {t with pulls := t.pulls + 1}

def emit (view : Nat) (sink : Sink) (a : Entry) (rest : Trace) : Trace :=
  if view < 2 then
    match sink a with
    | some f => ⟨1,[a],.inl f⟩
    | none => ⟨rest.pulls + 1,a :: rest.attempts,rest.verdict⟩
  else pull rest

def interpret (nodes : Nat) (k : Kernel) (mask : Nat) (c : Control Row)
    (i : Input) : Fault ⊕ Option (Event × Row) :=
  if c.index ≥ limit ∨ (c.index + 1) * nodes > 16777216 then .inl (4,c.index)
  else match i with
    | .inl f => .inl f
    | .inr row =>
      if row.length ≠ 4 then .inl (25,c.index)
      else (policy k mask c.user c.last row).map (fun code => (code,c.index)) id

def reference (nodes : Nat) (k : Kernel) (engine : Engine D) (mask view : Nat)
    (sink : Sink) (d : D) (c : Control Row) (emitted : Nat) : List Input → Trace
  | [] =>
    if c.index = 0 then ⟨0,[],.inl (4,0)⟩
    else ⟨0,[],.inr ⟨c.user,c.last,c.index,emitted⟩⟩
  | i :: rest =>
    match interpret nodes k mask c i with
    | .inl f => ⟨1,[],.inl f⟩
    | .inr none => pull (reference nodes k engine mask view sink d c.skip emitted rest)
    | .inr (some (e,u)) =>
      let r := engine d e
      emit view sink ⟨c.index,e,r.2⟩
        (reference nodes k engine mask view sink r.1 (c.receive u r.2) (emitted+1) rest)

def decode : Row → Option Event
  | [op,who,arg,n] => some ⟨op,who,arg,n⟩
  | _ => none

def fetch (mask idx : Nat) (i : Input) : Fault ⊕ Event :=
  if idx ≥ limit then .inl (4,idx)
  else match i with
    | .inl f => .inl f
    | .inr row =>
      match decode row with
      | none => .inl (25,idx)
      | some e =>
        if e.op > 7 ∨ mask.testBit e.op = false then .inl (26,idx)
        else .inr e

def loop (engine : Engine D) (mask view : Nat) (sink : Sink) (d : D)
    (idx : Nat) (last : Row) (stack : List Entry) : List Input → Trace
  | [] =>
    if idx = 0 then ⟨0,stack.reverse,.inl (4,0)⟩
    else ⟨idx,stack.reverse,.inr ⟨[],last,idx,idx⟩⟩
  | i :: rest =>
    match fetch mask idx i with
    | .inl f => ⟨idx+1,stack.reverse,.inl f⟩
    | .inr e =>
      let r := engine d e
      if view < 2 then
        let a : Entry := ⟨idx,e,r.2⟩
        match sink a with
        | some f => ⟨idx+1,(a :: stack).reverse,.inl f⟩
        | none => loop engine mask view sink r.1 (idx+1) r.2 (a :: stack) rest
      else loop engine mask view sink r.1 (idx+1) r.2 stack rest

def scan (engine : Engine D) (width : Nat) (mask view : Nat) (sink : Sink)
    (d : D) (xs : List Input) : Trace :=
  loop engine mask view sink d 0 (List.replicate width 0) [] xs

theorem size {code roots : Zyme.Rows} (h : Direct.pattern code roots = true) :
    code.length = 5 := by
  unfold Direct.pattern at h
  split at h
  · exact (of_decide_eq_true h).1
  · contradiction

theorem work (idx : Nat) (ok : idx < limit) : (idx+1) * 5 ≤ 16777216 := by
  unfold limit at ok
  omega

theorem shape {row : Row} (h : decode row = none) : row.length ≠ 4 := by
  intro eq
  match row with
  | [_,_,_,_] => contradiction
  | [] | [_] | [_,_] | [_,_,_] | _::_::_::_::_::_ => simp at eq

theorem decoded {row : Row} {e : Event} (h : decode row = some e)
    (fit : Fits (.inr row)) : row = Direct.wire e ∧ e.fits = true := by
  unfold decode at h
  split at h
  · cases h
    exact ⟨rfl,by simpa [Fits,Event.fits] using fit⟩
  · contradiction

theorem routed {mask idx : Nat} {x : Input} {e : Event} (h : fetch mask idx x = .inr e) :
    gate mask e = true := by
  unfold fetch at h
  split at h <;> try contradiction
  split at h <;> try contradiction
  split at h <;> try contradiction
  split at h <;> try contradiction
  cases h
  rename_i ok
  simp [gate] at *
  exact ⟨by omega,ok.2⟩

theorem instruction (mask idx : Nat) (last : Row) {i : Input} (fit : Fits i) :
    interpret 5 Direct.forward mask ⟨[],last,idx⟩ i =
      (fetch mask idx i).map id (fun e => some (e,[])) := by
  by_cases cap : idx ≥ limit
  · simp [interpret,fetch,cap]
  have cost := work idx (by omega)
  cases i with
  | inl f => simp [interpret,fetch,cap,Nat.not_lt.mpr cost]
  | inr row =>
    cases eq : decode row with
    | none => simp [interpret,fetch,cap,Nat.not_lt.mpr cost,eq,shape eq]
    | some e =>
      obtain ⟨rfl,valid⟩ := decoded eq fit
      have guardEq : gate mask e = true ↔ ¬(e.op > 7 ∨ mask.testBit e.op = false) := by
        simp [gate]
        omega
      have len : (Direct.wire e).length = 4 := rfl
      simp only [interpret,fetch,cap,Nat.not_lt.mpr cost,or_self,ite_false,len,
        ne_eq,not_true_eq_false,eq,Direct.route mask last valid,Direct.bypass,guardEq]
      by_cases denied : e.op > 7 ∨ mask.testBit e.op = false
      · rw [ite_eq_right (show ¬¬(e.op > 7 ∨ mask.testBit e.op = false) from fun no => no denied),ite_eq_left denied]; rfl
      · rw [ite_eq_left denied,ite_eq_right denied]; rfl

end Adaptive.Scan
