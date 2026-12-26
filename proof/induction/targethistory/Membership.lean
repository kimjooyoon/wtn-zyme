import Circuit

namespace TargetHistory

open RewardRead

abbrev Bytes := List UInt8

structure Query where
  id : Bytes
  lookup : Bytes
  author : Bytes
  reader : Bytes
  claim : Bytes

structure Transfer where
  claim : Bytes
  recipient : Bytes

def find (key : Bytes) : List Transfer → Option Bytes
  | [] => none
  | row :: log => if row.claim = key then some row.recipient else find key log

def facts (q : Query) (to_ : Option Bytes) : Facts :=
  ⟨decide (q.lookup = q.id),decide (q.reader = q.author),false,to_.isSome,
    true,true,true,true,decide (to_ = some q.author)⟩

def read (p : Zyme.Packet) (q : Query) (log : List Transfer) :=
  Zyme.invoke p (input (facts q (find q.claim log)) 100)

def mine (q : Query) (log : List Transfer) :=
  q.lookup = q.id ∧ q.reader = q.author ∧ find q.claim log = some q.author

theorem receipt_iff {p : Zyme.Packet} (ok : Faithful p) (q : Query) (log : List Transfer) :
    read p q log = typed [6,100,5,95] ↔ mine q log := by
  change read p q log = typed [6,100,charge 100,net 100] ↔ _
  rw [read,disclose ok]
  have pos : Book.fee 100 < (100 : UInt64).toNat := by decide
  simp only [facts,mine,show (100 : UInt64).toNat = 100 by rfl] at *
  cases find q.claim log <;> simp [pos]

theorem at_position {q : Query} {log : List Transfer} (matched : mine q log) :
    ∃ pre post, log = pre ++ ⟨q.claim,q.author⟩ :: post ∧ ∀ r ∈ pre, r.claim ≠ q.claim := by
  have exists_ := matched.2.2
  clear matched
  induction log with
  | nil => simp [find] at exists_
  | cons r log ih =>
    cases r with
    | mk name who =>
      by_cases hit : name = q.claim
      · simp [find,hit] at exists_
        exact ⟨[],log,by simp [hit,exists_],by simp⟩
      · simp [find,hit] at exists_
        obtain ⟨pre,post,h,k⟩ := ih exists_
        exact ⟨⟨name,who⟩::pre,post,by simp [h],by simpa [hit] using k⟩

theorem first_match (key : Bytes) {log : List Transfer} {who : Bytes}
    (found : find key log = some who) (rest : List Transfer) :
    find key (log ++ rest) = some who := by
  induction log with
  | nil => simp [find] at found
  | cons r log ih =>
    by_cases hit : r.claim = key
    · simpa [find,hit] using found
    · simpa [find,hit] using ih (by simpa [find,hit] using found)

theorem stable {q : Query} {log : List Transfer} (matched : mine q log)
    (extra : List Transfer) : mine q (log ++ extra) :=
  ⟨matched.1,matched.2.1,first_match _ matched.2.2 _⟩

theorem other_recipient (q : Query) {who : Bytes} (different : who ≠ q.author)
    (rest : List Transfer) : ¬ mine q (⟨q.claim,who⟩ :: rest) := by
  simp [mine,find,different]

theorem syntax_alone {α : Type} (pin : α) (q : Query)
    (lookup : q.lookup = q.id) (author : q.reader = q.author) :
    ¬ ∃ recognizes : α → Query → Bool, ∀ log,
      recognizes pin q = true ↔ mine q log := by
  rintro ⟨recognizes,h⟩
  have hit := (h [⟨q.claim,q.author⟩]).mpr ⟨lookup,author,by simp [find]⟩
  have impossible := (h []).mp hit
  simp [mine,find] at impossible

structure Capture where
  query : Query
  log : List Transfer
  observed : List UInt64

def checked (s : Capture) := decide (
  output (facts s.query (find s.query.claim s.log)) 100 = s.observed)

structure Verified (p : Zyme.Packet) (s : Capture) : Prop where
  exact : read p s.query s.log = typed s.observed
  visible : s.observed = [6,100,5,95] ↔ mine s.query s.log

theorem verify {p : Zyme.Packet} (ok : Faithful p) {s : Capture} (hit : checked s = true) :
    Verified p s := by
  have same : read p s.query s.log = typed s.observed :=
    (ok.2 _ _).2.1.trans (congrArg typed (of_decide_eq_true hit))
  refine ⟨same,?_⟩
  rw [← receipt_iff ok,same]
  constructor
  · exact congrArg typed
  · intro h
    have eq := Option.some.inj h
    have lift := congrArg (List.map Prod.snd) eq
    simpa [Function.comp_def] using lift

theorem all_verified {p : Zyme.Packet} (ok : Faithful p) {rows : List Capture}
    (good : rows.all checked = true) : ∀ s ∈ rows, Verified p s :=
  fun _ h => verify ok (List.all_eq_true.mp good _ h)

end TargetHistory
