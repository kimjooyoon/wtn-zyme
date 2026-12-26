import Std

namespace Book

abbrev limit := 65536
abbrev cap := 1000000000

structure Coins where
  free : Nat := 0
  earned : Nat := 0
  deriving DecidableEq

def Coins.total (p : Coins) := p.free + p.earned
def plus (p q : Coins) : Coins := ⟨p.free + q.free, p.earned + q.earned⟩
def minus (p q : Coins) : Coins := ⟨p.free - q.free, p.earned - q.earned⟩
def take (p : Coins) (n : Nat) : Coins := ⟨min p.free n, n - min p.free n⟩
def fee (n : Nat) := (n + 19) / 20

inductive Claim where
  | missing
  | offered (owner : Nat) (reward : Coins)
  | cancelled (owner : Nat)
  deriving DecidableEq

def Claim.phase : Claim → Nat
  | .missing => 0
  | .offered .. => 1
  | .cancelled _ => 2

def Claim.reward : Claim → Coins
  | .offered _ p => p
  | _ => {}

def Claim.payer : Claim → Option Nat
  | .offered who _ => some who
  | _ => none

structure State where
  accounts : Std.TreeMap Nat Coins := {}
  claims : Std.TreeMap Nat Claim := {}
  fees : Coins := {}
  withdrawn : Nat := 0

def State.balance (s : State) (i : Nat) := s.accounts.getD i {}
def State.claim (s : State) (i : Nat) := s.claims.getD i .missing
def State.put (s : State) (i : Nat) (p : Coins) := {s with accounts := s.accounts.insert i p}
def State.save (s : State) (i : Nat) (c : Claim) := {s with claims := s.claims.insert i c}

@[simp] theorem balance_put (s : State) (i j : Nat) (p : Coins) :
    (s.put i p).balance j = if i = j then p else s.balance j := by
  simp [State.put, State.balance, Std.TreeMap.getD_insert]

@[simp] theorem claim_save (s : State) (i j : Nat) (c : Claim) :
    (s.save i c).claim j = if i = j then c else s.claim j := by
  simp [State.save, State.claim, Std.TreeMap.getD_insert]

@[simp] theorem balance_save (s : State) (i j : Nat) (c : Claim) :
    (s.save i c).balance j = s.balance j := rfl

@[simp] theorem claim_put (s : State) (i j : Nat) (p : Coins) :
    (s.put i p).claim j = s.claim j := rfl

structure Event where
  op : Nat
  who : Nat
  arg : Nat
  n : Nat
  deriving DecidableEq

def allowed (s : State) (e : Event) : Bool :=
  decide (e.who < limit ∧ e.arg < limit ∧ e.n ≤ cap) &&
  match e.op with
  | 0 => decide (e.arg = 0 ∧ e.n = 0)
  | 1 => decide (e.n = 0)
  | 2 | 3 => decide (e.arg = 0 ∧ 0 < e.n)
  | 4 => decide (e.arg = 0 ∧ 0 < e.n ∧ e.n ≤ (s.balance e.who).earned)
  | 5 => decide (2 ≤ e.n ∧ (s.claim e.arg) = .missing ∧ e.n ≤ (s.balance e.who).total)
  | 6 => decide (e.n = 0 ∧ (s.claim e.arg).payer = some e.who)
  | 7 => decide (2 ≤ e.n ∧ e.who ≠ e.arg ∧ e.n ≤ (s.balance e.who).total)
  | _ => false

def State.charge (s : State) (f : Coins) := {s with fees := plus s.fees f}
def State.cashout (s : State) (n : Nat) := {s with withdrawn := s.withdrawn + n}

def commit (s : State) (e : Event) : State :=
  let p := s.balance e.who
  match e.op with
  | 2 => s.put e.who (plus p ⟨0,e.n⟩)
  | 3 => s.put e.who (plus p ⟨e.n,0⟩)
  | 4 => (s.put e.who (minus p ⟨0,e.n⟩)).cashout e.n
  | 5 =>
    let d := take p e.n
    (s.put e.who (minus p d)).save e.arg (.offered e.who d)
  | 6 =>
    let r := (s.claim e.arg).reward
    (s.put e.who (plus p r)).save e.arg (.cancelled e.who)
  | 7 =>
    let d := take p e.n
    let f := take d (fee e.n)
    let t := (s.put e.who (minus p d)).put e.arg (plus (s.balance e.arg) (minus d f))
    t.charge f
  | _ => s

abbrev Row := List Nat

def success (s : State) (e : Event) : Row :=
  let p := s.balance e.who
  let c := if e.op = 1 ∨ e.op = 5 ∨ e.op = 6 then s.claim e.arg else Claim.missing
  let q := if e.op = 7 then s.balance e.arg else ({} : Coins)
  [1,p.free,p.earned,c.phase,c.reward.free,c.reward.earned,q.free,q.earned,
    s.fees.free,s.fees.earned,s.withdrawn]

def failed : Row := List.replicate 11 0

def step (s : State) (e : Event) : State × Row :=
  if allowed s e then
    let t := commit s e
    (t, success t e)
  else (s, failed)

def after (s : State) (e : Event) := (step s e).1

def tick (acc : State × List Row) (e : Event) : State × List Row :=
  let (t, r) := step acc.1 e
  (t, r :: acc.2)

def run (s : State) (events : List Event) : State × List Row :=
  let (t, rows) := events.foldl tick (s, [])
  (t, rows.reverse)

theorem take_total (p : Coins) (n : Nat) : (take p n).total = n := by
  simp [Coins.total, take]
  omega

theorem take_valid {p : Coins} {n : Nat} (h : n ≤ p.total) :
    (take p n).free ≤ p.free ∧ (take p n).earned ≤ p.earned := by
  unfold Coins.total at h
  simp [take]
  omega

theorem refund {p : Coins} {n : Nat} (h : n ≤ p.total) :
    plus (minus p (take p n)) (take p n) = p := by
  obtain ⟨a,b⟩ := take_valid h
  simp [plus, minus, Nat.sub_add_cancel a, Nat.sub_add_cancel b]

theorem free_first (p : Coins) (n : Nat) :
    (take p n).earned > 0 → (minus p (take p n)).free = 0 := by
  simp [take, minus]
  omega

theorem fee_ceiling (n : Nat) :
    n ≤ 20 * fee n ∧ 20 * fee n < n + 20 ∧ fee n ≤ n ∧
      (2 ≤ n → 0 < fee n ∧ fee n < n) := by
  unfold fee
  omega

theorem failed_iff (s : State) (e : Event) :
    (step s e).2 = failed ↔ allowed s e = false := by
  unfold step
  split <;> simp_all [success, failed, List.replicate_succ]

theorem failure_atomic {s : State} {e : Event} (h : (step s e).2 = failed) :
    after s e = s := by
  simp [after, step, (failed_iff s e).mp h]

theorem accepted {s : State} {e : Event} (h : allowed s e = true) :
    after s e = commit s e ∧ (step s e).2 = success (after s e) e := by
  simp [after, step, h]

end Book
