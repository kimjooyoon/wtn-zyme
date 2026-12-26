import Adaptive

namespace Adaptive

open Book

variable {U I : Type}

theorem certified (p : Program U I) (c : Control U) (xs : List I)
    (h : admissible (events (execute step p {} c xs).log) = true) :
    let t := execute step p {} c xs
    Certified (events t.log) (receipts t.log) :=
  certify _ _ h (congrArg Prod.snd (recorded p {} c xs))

theorem no_writes (p : Program U I) (s : State) (c : Control U) (xs : List I)
    (h : writes (execute step p s c xs).log = []) :
    (execute step p s c xs).ledger = s := by
  have eq := replay p s c xs
  dsimp only at eq
  rw [h, run_nil] at eq
  exact (congrArg Prod.fst eq).symm

theorem eligibility (p : Program U I) (a : Authority) (s : Store) (c : Control U)
    (rev : List Event) (xs : List I) (len : xs.length ≤ limit) :
    let es := writes (execute step p s.snapshot c xs).log
    (submit a s rev es).2 = true ↔
      rev = s.log ∧ es ≠ [] ∧ es.length ≤ s.writes ∧ debit es ≤ s.balance ∧
      ∀ e ∈ es, a.permit e = true ∧ e.n ≤ a.stepMax := by
  dsimp only
  unfold submit
  split
  · rename_i yes
    obtain ⟨same,ne,_,count,budget,scope,_⟩ := yes
    exact iff_of_true rfl ⟨same,ne,count,budget,fun e he => (scope e he).2.2⟩
  · rename_i no
    refine iff_of_false Bool.false_ne_true (fun h => no ?_)
    obtain ⟨same,ne,count,budget,permit⟩ := h
    refine ⟨same,ne,Nat.le_trans (bounded p s.snapshot c xs) len,count,budget,?_,?_⟩
    · intro e he
      exact ⟨(write_ops he).1,(write_ops he).2,permit e he⟩
    · rw [replay]
      exact clean _

theorem publish (p : Program U I) (a : Authority) (s : Store) (c : Control U)
    (rev : List Event) (xs : List I) :
    let t := execute step p s.snapshot c xs
    let es := writes t.log
    let result := submit a s rev es
    if result.2 then
      result.1.snapshot = t.ledger ∧ result.1.balance + debit es = s.balance ∧
      result.1.writes + es.length = s.writes ∧
      (∀ k, assets t.ledger k = assets s.snapshot k + incoming k es (written t.log)) ∧
      (∀ other more, submit other result.1 rev more = (result.1,false))
    else result.1 = s := by
  dsimp only
  split
  · rename_i yes
    obtain ⟨_,_,_,state,balance,count,_,_⟩ := committed yes
    have eq := replay p s.snapshot c xs
    dsimp only at eq
    rw [eq] at state
    refine ⟨state,balance,count,?_,fun other more => revision_once yes other more⟩
    intro k
    have h := committed_assets yes k
    dsimp only at h state
    rw [state,eq] at h
    exact h
  · rename_i no
    unfold submit at *
    split at no
    · exact False.elim (no rfl)
    · rename_i h
      rw [ite_eq_right h]

end Adaptive
