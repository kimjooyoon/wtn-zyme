import GroupPrice

namespace Price

open Grouped

inductive Reply where
  | ok (words : List Nat)
  | error (code position : Nat)
  deriving DecidableEq

def join : Reply → Reply → Reply
  | .error c i, _ => .error c i
  | .ok _, .error c i => .error c i
  | .ok a, .ok b => .ok (a ++ b)

def size (withQuote : Bool) (i : Nat) := (i+1) * (if withQuote then 56 else 16)

abbrev Handler := Group → Except Nat (List Nat)

def entry (k : Handler) (withQuote : Bool) (i : Nat) (x : Group) : Reply :=
  if size withQuote i > 16777207 then .error 4 (size withQuote i)
  else match k x with
    | .error e => .error e i
    | .ok r => .ok r

def batch (k : Handler) (withQuote : Bool) (i : Nat) : List Group → Reply
  | [] => .ok []
  | x :: xs => join (entry k withQuote i x) (batch k withQuote (i+1) xs)

def dispatch (f : Engine) (g : Charge) (withQuote : Bool) :=
  batch (group f g withQuote) withQuote 0

theorem join_assoc (a b c : Reply) : join (join a b) c = join a (join b c) := by
  cases a <;> cases b <;> cases c <;> simp [join]

theorem split_batch (k : Handler) (mode : Bool) (i : Nat) (xs ys : List Group) :
    batch k mode i (xs ++ ys) =
      join (batch k mode i xs) (batch k mode (i+xs.length) ys) := by
  induction xs generalizing i with
  | nil => simp [batch]; cases batch k mode i ys <;> simp [join]
  | cons x xs ih =>
    rw [List.cons_append,batch,batch,ih,join_assoc,List.length_cons]
    rw [show i+1+xs.length = i+(xs.length+1) by omega]

theorem first_error {k : Handler} {mode : Bool} {xs : List Group} {out : List Nat}
    {i c : Nat} {x : Group} (prefixOk : batch k mode i xs = .ok out)
    (room : size mode (i+xs.length) ≤ 16777207) (bad : k x = .error c) (tail : List Group) :
    batch k mode i (xs ++ x :: tail) = .error c (i+xs.length) := by
  rw [split_batch,prefixOk,batch,entry,ite_eq_right (Nat.not_lt.mpr room),bad]
  rfl

theorem first_limit {k : Handler} {mode : Bool} {xs : List Group} {out : List Nat}
    {i : Nat} (prefixOk : batch k mode i xs = .ok out)
    (full : size mode (i+xs.length) > 16777207) (x : Group) (tail : List Group) :
    batch k mode i (xs ++ x :: tail) = .error 4 (size mode (i+xs.length)) := by
  rw [split_batch,prefixOk,batch,entry,ite_eq_left full]
  rfl

theorem capacities (i : Nat) :
    (size false i ≤ 16777207 ↔ i < 1048575) ∧ (size true i ≤ 16777207 ↔ i < 299592) := by
  simp only [size,Bool.false_eq_true,ite_false,ite_true]
  omega

theorem preserved {src : Source} {p : Zyme.Packet} {price spendCode : Table}
    {q : Snapshot.Sample} (hp : Linked src p price) (hs : Projected q spendCode)
    (mode : Bool) :
    dispatch (compiled price) (quote spendCode) mode = dispatch (source p) (sourceCharge q) mode ∧
    dispatch (compiled price) (quote spendCode) mode = dispatch step charge mode := by
  unfold dispatch
  rw [group_same (compiled_step hp) (compiled_charge hs),
    group_same (source_step hp) (source_charge hs)]
  exact ⟨rfl,rfl⟩

theorem grouped_offer {src : Source} {p : Zyme.Packet} {price spendCode : Table}
    {q : Snapshot.Sample} (hp : Linked src p price) (hs : Projected q spendCode)
    (xs : List Entry) (flags : xs.all enabled = true)
    {s : Book.State} {who id : Nat}
    (offer : Book.allowed s ⟨5,who,id,(amount (0,0) xs).1⟩ = true)
    (funds : (s.balance who).total < limit) :
    let a := amount (0,0) xs
    let payer := s.balance who
    let t := Book.after s ⟨5,who,id,a.1⟩
    let d := (t.claim id).reward
    let x : Group := ⟨xs,UInt64.ofNat payer.earned,UInt64.ofNat payer.total⟩
    group (compiled price) (quote spendCode) true x =
      .ok [a.1,a.2,payer.total,a.1 + a.2 - payer.total,1,d.free,d.earned] ∧
    Book.plus (t.balance who) d = payer := by
  have cap : (amount (0,0) xs).1 ≤ 1000000000 := by
    simp [Book.allowed,Book.cap] at offer
    exact offer.1.2.2
  have bond : (amount (0,0) xs).2 ≤ (amount (0,0) xs).1 := no_overdraw _
  have safe : (amount (0,0) xs).1 + (amount (0,0) xs).2 < limit := by
    unfold limit
    omega
  have fit : fits (amount (0,0) xs) := by unfold fits; omega
  obtain ⟨pay,restore⟩ := Snapshot.offer_quote offer safe funds
  dsimp only
  refine ⟨?_,restore⟩
  rw [group_total (compiled_step hp) (compiled_charge hs) _ _ flags]
  dsimp only
  rw [ite_eq_left fit.1,finishGroup,ite_eq_left rfl,charge,← Snapshot.priced_exact fit,pay]

def paid (n : UInt64) : Entry := (n,1)
def unproved (n : UInt64) : Entry := (n,0)
def invalid (n : UInt64) : Entry := (n,2)

theorem order_sensitive :
    dispatch step charge false [⟨[paid 18446744073709551615,paid 1,invalid 0],0,0⟩] = .error 7 0 ∧
    dispatch step charge false [⟨[paid 18446744073709551615,invalid 0,paid 1],0,0⟩] = .error 27 0 :=
  by decide +kernel

theorem charge_overflow :
    let xs : List Group := [⟨[unproved 9223372036854775808],0,0⟩]
    dispatch step charge false xs = .ok [9223372036854775808,9223372036854775808] ∧
    dispatch step charge true xs = .error 7 0 := by decide +kernel

end Price
