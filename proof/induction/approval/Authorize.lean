import Opening
import Policy

namespace Approval

open Octets

inductive Check (α : Type) where
  | fault (code atIndex : Nat)
  | ok (result : α)
  deriving DecidableEq

structure Policy where
  span : Bytes
  sequence : Bytes
  digest : Bytes → Bytes

structure Consent where
  wtn : Bytes
  buyer : Nat
  steps : Nat
  action : Nat
  request : Bytes
  deriving DecidableEq

structure Record where
  consent : Consent
  ledger : Bytes
  orders : Nat
  wireLength : Nat
  wirePin : Bytes
  replyLength : Nat
  replyPin : Bytes
  chosen : UInt64
  deriving DecidableEq

structure Bound where
  record : Record
  wire : Bytes
  deriving DecidableEq

def admitted (a : Consent) :=
  2 ≤ a.steps ∧ a.steps ≤ 256 ∧ a.action ≤ 1 ∧ a.wtn.length = 40

def fits (r : Record) (xs : Bytes) :=
  119 ≤ xs.length ∧ xs.length ≤ 65534 ∧ xs.length + 2 = r.wireLength

instance (a : Consent) : Decidable (admitted a) := by unfold admitted; infer_instance
instance (r : Record) (xs : Bytes) : Decidable (fits r xs) := by unfold fits; infer_instance

def candidates (rows : List Record) (a : Consent) :=
  rows.filter fun r => decide (r.consent = a)

def issue (p : Policy) (a : Consent) (xs : Bytes) (r : Record) : Check Bound :=
  if fits r xs then
    if Shape p.span r.ledger r.orders xs then
      let wire := promote p.sequence a.steps a.action xs
      if p.digest wire = r.wirePin then .ok ⟨r,wire⟩ else .fault 31 1
    else .fault 31 0
  else .fault 4 0

def bind (p : Policy) (rows : List Record) (a : Consent) (xs : Bytes) : Check Bound :=
  if admitted a then
    match candidates rows a with
    | [] => .fault 36 0
    | [r] => issue p a xs r
    | _ => .fault 31 2
  else .fault 27 2

def Authorized (p : Policy) (rows : List Record) (a : Consent) (xs : Bytes) (b : Bound) :=
  admitted a ∧ candidates rows a = [b.record] ∧ fits b.record xs ∧
  Shape p.span b.record.ledger b.record.orders xs ∧
  b.wire = promote p.sequence a.steps a.action xs ∧ p.digest b.wire = b.record.wirePin

variable {p : Policy} {rows : List Record} {a : Consent} {xs : Bytes} {b : Bound}

theorem matching (r : Record) : r ∈ candidates rows a ↔ r ∈ rows ∧ r.consent = a := by
  simp [candidates]

theorem issued {r : Record} : issue p a xs r = .ok b ↔
    r = b.record ∧ fits b.record xs ∧ Shape p.span b.record.ledger b.record.orders xs ∧
      b.wire = promote p.sequence a.steps a.action xs ∧ p.digest b.wire = b.record.wirePin := by
  constructor
  · unfold issue
    split
    · rename_i len
      split
      · rename_i shape
        dsimp only
        split
        · rename_i ok
          intro h
          cases h
          exact ⟨rfl,len,shape,rfl,ok⟩
        · intro h; contradiction
      · intro h; contradiction
    · intro h; contradiction
  · rintro ⟨rfl,len,shape,wire,ok⟩
    rw [issue,ite_eq_left len,ite_eq_left shape]
    dsimp only
    rw [←wire,ite_eq_left ok]

theorem authorized : bind p rows a xs = .ok b ↔ Authorized p rows a xs b := by
  constructor
  · intro h
    unfold bind at h
    split at h
    · rename_i accept
      split at h
      · contradiction
      · rename_i r one
        obtain ⟨eq,rest⟩ := issued.mp h
        exact ⟨accept,one.trans (congrArg (fun x => [x]) eq),rest⟩
      · contradiction
    · contradiction
  · rintro ⟨accept,one,rest⟩
    rw [bind,ite_eq_left accept,one]
    exact issued.mpr ⟨rfl,rest⟩

theorem unique (ok : bind p rows a xs = .ok b) :
    b.record ∈ rows ∧ b.record.consent = a ∧
      ∀ r ∈ rows, r.consent = a → r = b.record := by
  have one := (authorized.mp ok).2.1
  have mem : b.record ∈ candidates rows a := by rw [one]; simp
  obtain ⟨inside,same⟩ := (matching _).mp mem
  refine ⟨inside,same,?_⟩
  intro r member equal
  have h := (matching r).mpr ⟨member,equal⟩
  rwa [one,List.mem_singleton] at h

theorem duplicate {r : Record} {l k t : List Record} (good : admitted a)
    (same : r.consent = a) :
    bind p (l ++ r :: (k ++ r :: t)) a xs = .fault 31 2 := by
  have count : 2 ≤ (candidates (l ++ r :: (k ++ r :: t)) a).length := by
    simp [candidates,List.filter_append,same]
    omega
  rw [bind,ite_eq_left good]
  split <;> simp_all

theorem absent (good : admitted a) (no : ∀ r ∈ rows, r.consent ≠ a) :
    bind p rows a xs = .fault 36 0 := by
  have empty : candidates rows a = [] := by
    simp [candidates,List.filter_eq_nil_iff]
    exact no
  rw [bind,ite_eq_left good,empty]

theorem preserved (pin : p.sequence.length = 32) (ok : bind p rows a xs = .ok b) :
    b.wire.length = b.record.wireLength ∧ restore p.span b.wire = xs ∧
      ((b.wire.drop 110).take 2).map UInt8.toNat = [a.steps-1,a.action] ∧
      1+(a.steps-1) = a.steps ∧ p.digest b.wire = b.record.wirePin := by
  obtain ⟨⟨lo,hi,mode,_⟩,_,⟨len,_,size⟩,shape,wire,digest⟩ := authorized.mp ok
  refine ⟨?_,?_,?_,?_,digest⟩
  · rw [wire,promotedSize pin len,size]
  · rw [wire,identity pin len shape]
  · rw [wire]; exact (controlExact pin len lo hi mode).1
  · omega

end Approval

run_cmd Rewards.audit [``Approval.matching,``Approval.issued,``Approval.authorized,
  ``Approval.unique,``Approval.duplicate,``Approval.absent,``Approval.preserved]
