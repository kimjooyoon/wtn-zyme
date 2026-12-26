import RewardFlow

namespace RewardFlow

open Adaptive Book Rewards

theorem collision (s : Journal) (first retry other : Evidence)
    (ok : verdict s first = 0)
    (seen : retry.p.key = first.p.key)
    (fresh : verdict (record s first) other = 0)
    (same : retry.p.event = other.p.event) :
    let prior := record s first
    let account := other.p.recipient
    events [first,retry] = events [first,other] ∧
    run s.book (events [first,retry]) = run s.book (events [first,other]) ∧
    selected s [first,retry] = [first] ∧ selected s [first,other] = [first,other] ∧
    (replay s [first,retry]).book = prior.book ∧
    (prior.book.balance account).total < ((replay s [first,other]).book.balance account).total := by
  have eq : events [first,retry] = events [first,other] := by simp [events,same]
  have blocked : verdict (record s first) retry ≠ 0 := (once ok [] retry seen).1
  have paid := (amounts fresh).2.1
  have split := ((valid _ _).mp fresh).2.2.2.2.1
  have pos := (of_decide_eq_true split).2.1
  refine ⟨eq,congrArg (run s.book) eq,?_,?_,?_,?_⟩
  · simp [selected,ok,blocked]
  · simp [selected,ok,fresh]
  · simp [Rewards.replay,rejection blocked]
  · change _ < ((record (record s first) other).book.balance other.p.recipient).total
    rw [paid]
    exact Nat.lt_add_of_pos_right (Nat.pos_of_ne_zero pos)

def codes (s : Journal) : List Evidence → List Nat
  | [] => []
  | e :: es => verdict s e :: codes (record s e) es

structure Capture where
  source : Nat
  pre : List Event
  attempts : List Evidence
  status : List Nat
  ids : List (Nat × Nat)
  trace : Scan.Trace
  balances : Row

namespace Capture

def before (c : Capture) := initial c.source c.pre
def posts (c : Capture) := selected c.before c.attempts
def issued (c : Capture) := batch c.source c.pre c.attempts
def receipts (c : Capture) := expected c.source c.pre c.attempts
def final (c : Capture) := replay c.before c.attempts

def checked (c : Capture) : Bool :=
  decide (ready c.pre = true ∧ c.issued.length ≤ limit ∧ c.issued.length ≠ 0 ∧
    c.status = codes c.before c.attempts ∧ c.ids = keys c.posts ∧
    c.trace = visible c.issued c.receipts ∧ c.balances = snapshot c.final)

def Verified (c : Capture) (q : Zyme.Packet) : Prop :=
  Certified c.issued c.receipts ∧ agrees q c.issued c.trace ∧
  (run {} c.issued).1 = c.final.book ∧ c.balances = snapshot c.final ∧
  c.status = codes c.before c.attempts ∧ c.final.keys = c.ids.reverse ∧
  c.ids.reverse.Nodup ∧ decode c.pre c.ids c.trace = c.posts.map Evidence.p ∧
  ∀ k, assets c.final.book k = assets c.before.book k

end Capture

theorem verified {q : Zyme.Packet} (valid : Zyme.check q = some ())
    (hot : Direct.detects q 4 [] 255 = true) {c : Capture} (h : c.checked = true) :
    c.Verified q := by
  obtain ⟨ok,len,pos,status,ids,trace,balances⟩ := of_decide_eq_true h
  obtain ⟨cert,agree⟩ := compiled valid hot c.source c.pre c.attempts ok len pos
  unfold Capture.Verified
  rw [ids,trace]
  refine ⟨cert,agree,congrArg Prod.fst (projected ..),balances,status,?_,?_,recover_trace ..,
    preserved c.before c.attempts⟩
  · change (replay c.before c.attempts).keys = _
    rw [ledger_keys]
    exact List.append_nil _
  · exact (no_duplicates c.before c.attempts (List.nodup_nil)).1

theorem reject_key (c : Capture) (other : List (Nat × Nat)) (ok : c.checked = true)
    (different : other ≠ c.ids) : {c with ids := other}.checked = false := by
  have eq := (of_decide_eq_true ok).2.2.2.2.1
  have neq : other ≠ keys c.posts := fun h => different (h.trans eq.symm)
  unfold Capture.checked
  apply decide_eq_false
  intro h
  exact neq h.2.2.2.2.1

end RewardFlow
