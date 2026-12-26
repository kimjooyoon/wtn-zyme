import Rewards

namespace Ordered

inductive Action where
  | blocked
  | verify
  | replayed
  deriving DecidableEq

def missing (haveFields required : List Nat) :=
  required.filter (fun k => decide (k ∉ haveFields))

def link (haveFields required : List Nat) (linked : Bool) : Action × List Nat :=
  let gap := missing haveFields required
  if gap.isEmpty then (if linked then .replayed else .verify,[]) else (.blocked,gap)

variable {haveFields needed more : List Nat} {linked : Bool}

theorem coverage :
    missing haveFields needed = [] ↔ ∀ k ∈ needed, k ∈ haveFields := by
  simp [missing,List.filter_eq_nil_iff]

theorem authorized :
    (link haveFields needed linked).1 = .replayed ↔
    linked = true ∧ ∀ k ∈ needed, k ∈ haveFields := by
  rw [← coverage]
  cases linked <;> cases h : missing haveFields needed <;> simp [link,h]

theorem absent (k : Nat) (required : k ∈ needed) (lost : k ∉ haveFields) :
    (link haveFields needed linked).1 = .blocked ∧
    k ∈ (link haveFields needed linked).2 := by
  have miss : k ∈ missing haveFields needed := by simp [missing,required,lost]
  cases h : missing haveFields needed with
  | nil => simp [h] at miss
  | cons a xs => rw [h] at miss; simpa [link,h] using miss

theorem strengthen (h : (link haveFields (needed ++ more) linked).1 = .replayed) :
    (link haveFields needed linked).1 = .replayed ∧
    (link haveFields more linked).1 = .replayed := by
  obtain ⟨pin,covers⟩ := authorized.mp h
  constructor
  · exact authorized.mpr ⟨pin,fun k hk => covers k (List.mem_append_left _ hk)⟩
  · exact authorized.mpr ⟨pin,fun k hk => covers k (List.mem_append_right _ hk)⟩

end Ordered

run_cmd Rewards.audit [``Ordered.coverage,``Ordered.authorized,``Ordered.absent,``Ordered.strengthen]
