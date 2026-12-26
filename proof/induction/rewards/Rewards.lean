import Transitions
import Assets
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace Rewards

open Book

structure Review where
  source : Nat
  question : Nat
  text : Nat
  author : Nat
  reader : Nat
  sponsor : Nat
  reviewer : Nat
  amount : Nat
  consent : Nat
  active : Nat
  approved : Nat

structure Payment where
  source : Nat
  receipt : Nat
  given : Nat
  payer : Nat
  recipient : Nat
  gross : Nat
  charge : Nat
  net : Nat

structure Evidence where
  q : Review
  p : Payment
  row : Row

structure Journal where
  source : Nat
  book : State
  history : List Payment

def Payment.key (p : Payment) := (p.source, p.receipt)
def Payment.event (p : Payment) : Event := ⟨7, p.payer, p.recipient, p.gross⟩
def Journal.keys (s : Journal) := s.history.map Payment.key

def bound (s : Journal) (q : Review) (p : Payment) : Bool :=
  decide (s.source ≠ 0 ∧ s.source = q.source ∧ q.source = p.source ∧
    q.text ≠ 0 ∧ q.text = p.receipt ∧ q.question ≠ 0)

def reviewed (q : Review) : Bool :=
  decide (q.consent = 1 ∧ q.active = 1 ∧ q.approved = 1 ∧ q.author ≠ 0 ∧ q.author = q.reader ∧
    q.sponsor ≠ 0 ∧ q.sponsor ≠ q.author ∧ q.reviewer ≠ 0 ∧ q.reviewer ≠ q.author)

def matchesReview (q : Review) (p : Payment) : Bool :=
  decide (p.given = 1 ∧ p.payer = q.sponsor ∧ p.recipient = q.author ∧ p.gross = q.amount)

def apportioned (p : Payment) : Bool :=
  decide (p.charge = fee p.gross ∧ p.net ≠ 0 ∧ p.charge + p.net = p.gross)

def verdict (s : Journal) (e : Evidence) : Nat :=
  if !bound s e.q e.p then 1
  else if e.p.key ∈ s.keys then 2
  else if !reviewed e.q then 3
  else if !matchesReview e.q e.p then 4
  else if !apportioned e.p then 5
  else if !allowed s.book e.p.event then 6
  else if (step s.book e.p.event).2 ≠ e.row then 7
  else 0

def record (s : Journal) (e : Evidence) : Journal :=
  if verdict s e = 0 then
    ⟨s.source, after s.book e.p.event, e.p :: s.history⟩
  else s

def replay (s : Journal) (es : List Evidence) := es.foldl record s

theorem valid (s : Journal) (e : Evidence) :
    verdict s e = 0 ↔ bound s e.q e.p = true ∧ e.p.key ∉ s.keys ∧ reviewed e.q = true ∧
      matchesReview e.q e.p = true ∧ apportioned e.p = true ∧
      allowed s.book e.p.event = true ∧ (step s.book e.p.event).2 = e.row := by
  simp only [verdict]
  split <;> simp_all <;> repeat' first | split <;> simp_all

theorem rejection {s : Journal} {e : Evidence} (h : verdict s e ≠ 0) :
    record s e = s := by simp [record,h]

theorem admission {s : Journal} {e : Evidence} (h : verdict s e = 0) :
    (record s e).book = after s.book e.p.event ∧
    (record s e).history = e.p :: s.history ∧
    (step s.book e.p.event).2 = e.row := by
  simp [record,h,((valid s e).mp h).2.2.2.2.2.2]

theorem authorized {s : Journal} {e : Evidence} (h : verdict s e = 0) :
    (e.p.source = s.source ∧ e.p.receipt = e.q.text ∧ e.p.key ∉ s.keys) ∧
    (e.q.consent = 1 ∧ e.q.active = 1 ∧ e.q.approved = 1 ∧ e.q.reviewer ≠ e.q.author) ∧
    (e.p.given = 1 ∧ e.p.payer = e.q.sponsor ∧ e.p.recipient = e.q.author ∧
    e.p.recipient = e.q.reader ∧ e.p.payer ≠ e.p.recipient ∧ e.p.gross = e.q.amount) := by
  obtain ⟨b,k,r,m,_⟩ := (valid s e).mp h
  simp only [bound,reviewed,matchesReview,decide_eq_true_eq] at b r m
  exact ⟨⟨(b.2.1.trans b.2.2.1).symm,b.2.2.2.2.1.symm,k⟩,
    ⟨r.1,r.2.1,r.2.2.1,r.2.2.2.2.2.2.2.2⟩,
    m.1,m.2.1,m.2.2.1,m.2.2.1.trans r.2.2.2.2.1,
    by rw [m.2.1,m.2.2.1]; exact r.2.2.2.2.2.2.1,m.2.2.2⟩

theorem excluded (s : Journal) (e : Evidence)
    (h : e.q.sponsor = e.q.author ∨ e.p.payer = e.p.recipient ∨
      e.q.reviewer = e.q.author ∨ e.q.author ≠ e.p.recipient ∨ e.q.reader ≠ e.p.recipient) :
    record s e = s := by
  apply rejection
  intro ok
  obtain ⟨_,⟨_,_,_,rev⟩,_,payer,recipient,reader,ne,_⟩ := authorized ok
  rcases h with self | self | self | wrong | wrong
  · exact ne (payer.trans (self.trans recipient.symm))
  · exact ne self
  · exact rev self
  · exact wrong recipient.symm
  · exact wrong reader.symm

theorem text_scope (s : Journal) (e : Evidence) (q : Nat) (pos : q ≠ 0) (old : e.q.question ≠ 0) :
    record s {e with q := {e.q with question := q}} = record s e := by
  simp [record,verdict,bound,pos,old,reviewed,matchesReview]

theorem amounts {s : Journal} {e : Evidence} (h : verdict s e = 0) :
    let t := (record s e).book
    (t.balance e.p.payer).total + e.p.gross = (s.book.balance e.p.payer).total ∧
    (t.balance e.p.recipient).total = (s.book.balance e.p.recipient).total + e.p.net ∧
    t.fees.total = s.book.fees.total + e.p.charge ∧
    e.p.charge = fee e.p.gross ∧ e.p.charge + e.p.net = e.p.gross := by
  obtain ⟨_,_,_,_,split,ok,_⟩ := (valid s e).mp h
  simp only [apportioned,decide_eq_true_eq] at split
  obtain ⟨_,_,_,debit,credit,cost⟩ := pay ok
  simp only [(admission h).1,Payment.event]
  omega

theorem other_account {s : Journal} {e : Evidence} (i : Nat)
    (a : e.p.payer ≠ i) (b : e.p.recipient ≠ i) :
    (record s e).book.balance i = s.book.balance i := by
  by_cases h : verdict s e = 0
  · rw [(admission h).1]
    exact account_local _ _ a (fun _ => b)
  · rw [rejection h]

theorem conserved (s : Journal) (e : Evidence) (k : Kind) :
    assets (record s e).book k = assets s.book k := by
  by_cases h : verdict s e = 0
  · rw [(admission h).1,conservation]
    simp [received,influx,Payment.event]
  · rw [rejection h]

theorem preserved (s : Journal) (es : List Evidence) (k : Kind) :
    assets (replay s es).book k = assets s.book k := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih => exact (ih (record s e)).trans (conserved s e k)

theorem keys_step (s : Journal) (e : Evidence) :
    (record s e).keys = if verdict s e = 0 then e.p.key :: s.keys else s.keys := by
  by_cases h : verdict s e = 0 <;> simp [record,Journal.keys,h]

theorem unique (s : Journal) (es : List Evidence) (h : s.keys.Nodup) :
    (replay s es).keys.Nodup := by
  induction es generalizing s with
  | nil => exact h
  | cons e es ih =>
    apply ih
    rw [keys_step]
    split
    · rename_i ok
      exact List.nodup_cons.mpr ⟨((valid s e).mp ok).2.1,h⟩
    · exact h

theorem retained (s : Journal) (es : List Evidence) (key : Nat × Nat) (h : key ∈ s.keys) :
    key ∈ (replay s es).keys := by
  induction es generalizing s with
  | nil => exact h
  | cons e es ih =>
    apply ih
    rw [keys_step]
    split <;> simp [h]

theorem once {s : Journal} {e : Evidence} (ok : verdict s e = 0) (es : List Evidence)
    (retry : Evidence) (same : retry.p.key = e.p.key) :
    let t := replay (record s e) es
    verdict t retry ≠ 0 ∧ record t retry = t := by
  have mem : retry.p.key ∈ (record s e).keys := by simp [keys_step,ok,same]
  have seen := retained (record s e) es _ mem
  have no : verdict (replay (record s e) es) retry ≠ 0 :=
    fun h => ((valid _ _).mp h).2.1 seen
  exact ⟨no,rejection no⟩

def gross (s : Journal) := (s.history.map Payment.gross).sum
def net (s : Journal) := (s.history.map Payment.net).sum

theorem reconcile (s : Journal) (es : List Evidence) :
    let t := replay s es
    t.book.fees.total + net t + gross s = s.book.fees.total + net s + gross t := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    change (replay (record s e) es).book.fees.total + net (replay (record s e) es) + gross s =
      s.book.fees.total + net s + gross (replay (record s e) es)
    by_cases ok : verdict s e = 0
    · have tail := ih (record s e)
      obtain ⟨_,_,fees,_,amount⟩ := amounts ok
      simp only [gross,net,(admission ok).2.1,List.map_cons,List.sum_cons] at tail ⊢
      omega
    · rw [rejection ok]
      exact ih s

def seed (free earned : Nat) : Journal :=
  ⟨1,({} : State).put 1 ⟨free,earned⟩,[]⟩

def snapshot (s : Journal) : List Nat :=
  let coins (p : Coins) := [p.free,p.earned]
  ([1,2,3,4].flatMap fun i => coins (s.book.balance i)) ++ coins s.book.fees ++
    [s.book.withdrawn,s.history.length]

def probe (s : Journal) (e : Evidence) :=
  verdict s e :: snapshot (record s e)

open Lean

def audit (names : List Name) : Elab.Command.CommandElabM Unit := do
  for n in names do
    unless (← getEnv).find? n |>.any (·.isTheorem) do throwError "{n}"
    for ax in ← Lean.collectAxioms n do
      unless [``propext,``Classical.choice,``Quot.sound].contains ax do throwError "{n} {ax}"

end Rewards
