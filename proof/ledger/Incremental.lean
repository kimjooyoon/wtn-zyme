import Frame
import Projection

namespace Book

def addIssued (gross : Nat) (s : State) (e : Event) :=
  if allowed s e ∧ (e.op = 2 ∨ e.op = 3) then gross + e.n else gross

def updateHeld (esc : Nat) (s : State) (e : Event) :=
  if allowed s e then
    if e.op = 5 then esc + e.n
    else if e.op = 6 then esc - (s.claim e.arg).reward.total else esc
  else esc

theorem total_increment (s : State) (e : Event) :
    addIssued (total s) s e = total (after s e) := by
  unfold total
  rw [conservation, conservation]
  simp only [addIssued, received, failed_iff]
  by_cases h : allowed s e
  · simp [h, influx]
    by_cases a : e.op = 2 <;> by_cases b : e.op = 3 <;> simp [a,b] <;> omega
  · simp [h]

theorem escrow_edit (s : State) (e : Event) (i : e.arg < limit) (k : Kind) :
    escrow (after s e) k + (s.claim e.arg).reward.part k =
      escrow s k + ((after s e).claim e.arg).reward.part k :=
  sum_edit i (fun j => (s.claim j).reward.part k)
    (fun j => ((after s e).claim j).reward.part k)
    (fun j hj => by rw [claim_local s e (fun _ => hj)])

theorem held_edit (s : State) (e : Event) (i : e.arg < limit) :
    held (after s e) + (s.claim e.arg).reward.total =
    held s + ((after s e).claim e.arg).reward.total := by
  have combine (a b c d w x y z : Nat) (h : a + c = w + y) (k : b + d = x + z) :
      a + b + (c + d) = w + x + (y + z) := by omega
  exact combine _ _ _ _ _ _ _ _ (escrow_edit s e i .free) (escrow_edit s e i .earned)

theorem held_increment (s : State) (e : Event) :
    updateHeld (held s) s e = held (after s e) := by
  unfold updateHeld
  split
  · rename_i h
    have i : e.arg < limit := by simp [allowed] at h; exact h.1.2.1
    have eq := held_edit s e i
    rcases e with ⟨op,w,a,n⟩
    simp only at *
    split
    · subst op
      have old : s.claim a = .missing := by simp [allowed] at h; exact h.2.2.1
      rw [old, (offer h).2.2.2, show Claim.missing.reward.total = 0 from rfl, Nat.add_zero] at eq
      exact eq.symm
    · split
      · subst op
        rw [(cancel h).2.2.1, show ({} : Coins).total = 0 from rfl, Nat.add_zero] at eq
        exact Nat.sub_eq_of_eq_add eq.symm
      · rename_i ha hb
        have ne : ¬(op = 5 ∨ op = 6) := by simp [ha,hb]
        have hc := claim_local (k:=a) s ⟨op,w,a,n⟩ (fun hm => (ne hm).elim)
        rw [hc] at eq
        exact (Nat.add_right_cancel eq).symm
  · rename_i h
    have bad := (failed_iff s e).mpr (by simpa using h)
    exact congrArg held (failure_atomic bad).symm

def cached (s : State) (ok : Bool) (gross esc : Nat) : Row :=
  [ok.toNat,gross,gross - s.withdrawn - s.fees.total - esc,esc,s.fees.total,0,s.withdrawn,1]

theorem cached_audit (s : State) (ok : Bool) :
    cached s ok (total s) (held s) = auditRow s ok := by
  have eq : people s + held s + s.fees.total + s.withdrawn = total s := by
    simp [people,held,Coins.total,total,assets,Coins.part]
    omega
  change _ = [ok.toNat,total s,people s,held s,s.fees.total,0,s.withdrawn,
    (decide (people s + held s + s.fees.total + s.withdrawn = total s)).toNat]
  have exactBal : total s - s.withdrawn - s.fees.total - held s = people s := by omega
  simp [cached, eq, exactBal]

def incremental (s : State) (gross esc : Nat) : List Event → List Row
  | [] => []
  | e :: es =>
    let g := addIssued gross s e
    let h := updateHeld esc s e
    cached (after s e) (allowed s e) g h :: incremental (after s e) g h es

theorem incremental_sound (s : State) (es : List Event) :
    incremental s (total s) (held s) es = auditing s es := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    rw [incremental, auditing, total_increment, held_increment, cached_audit, ih]

theorem from_blank (s : State) (hc : s.claims = {}) (hf : assets s .free = 0)
    (he : assets s .earned = 0) (es : List Event) :
    incremental s 0 0 es = auditing s es := by
  have h := incremental_sound s es
  have z : held s = 0 := by
    unfold held
    rw [escrow_blank hc, escrow_blank hc]
  have t : total s = 0 := by rw [total, hf, he]
  rw [z, t] at h
  exact h

theorem incremental_empty (es : List Event) :
    incremental {} 0 0 es = auditing {} es :=
  from_blank {} rfl (assets_empty _) (assets_empty _) es

end Book
