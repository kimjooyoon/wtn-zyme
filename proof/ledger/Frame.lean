import Bounds

namespace Book

def Event.fits (e : Event) : Bool :=
  decide (e.op < UInt64.size ∧ e.who < UInt64.size ∧ e.arg < UInt64.size ∧ e.n < UInt64.size)

def admissible (es : List Event) : Bool :=
  decide (1 ≤ es.length ∧ es.length ≤ limit) && es.all Event.fits

def Certified (es : List Event) (rs : List Row) : Prop :=
  let s := (run {} es).1
  admissible es = true ∧ (run {} es).2 = rs ∧ rs.length = es.length ∧
  (∀ r ∈ rs, ValidRow r) ∧ Safe s ∧ (∀ i, (s.claim i).fits) ∧
  ∀ k, liquid s k + escrow s k + s.fees.part k +
    (if k = .earned then s.withdrawn else 0) = incoming k es rs

theorem certify (es : List Event) (rs : List Row) (h : admissible es = true)
    (same : (run {} es).2 = rs) : Certified es rs := by
  subst rs
  have len : es.length ≤ limit := by
    simp [admissible] at h
    exact h.1.2
  obtain ⟨safe, count, valid⟩ := frame_safe es len
  exact ⟨h, rfl, count, valid, safe, fits_trace es, empty_conservation es⟩

theorem balance_after (es tail : List Event) (s : State) {w : Nat} (hw : w < limit) :
    let (t, prefixRows) := run s es
    let p := t.balance w
    run s (es ++ ⟨0,w,0,0⟩ :: tail) =
      ((run t tail).1, prefixRows ++
        [1,p.free,p.earned,0,0,0,0,0,t.fees.free,t.fees.earned,t.withdrawn] :: (run t tail).2) := by
  rw [run_append]
  simp only [run_cons, after, read_balance _ hw]

theorem claim_after (es tail : List Event) (s : State) {w a : Nat}
    (hw : w < limit) (ha : a < limit) :
    let (t, prefixRows) := run s es
    let p := t.balance w
    let c := t.claim a
    run s (es ++ ⟨1,w,a,0⟩ :: tail) =
      ((run t tail).1, prefixRows ++
        [1,p.free,p.earned,c.phase,c.reward.free,c.reward.earned,0,0,
         t.fees.free,t.fees.earned,t.withdrawn] :: (run t tail).2) := by
  rw [run_append]
  simp only [run_cons, after, read_claim _ hw ha]

theorem cancelled_forever (es : List Event) (s : State) {w a : Nat}
    (h : s.claim a = .cancelled w) : (run s es).1.claim a = .cancelled w := by
  induction es generalizing s with
  | nil => exact h
  | cons e es ih =>
    rw [run_cons]
    apply ih
    by_cases ok : allowed s e = true
    · rw [claim_local, h]
      intro hit heq
      rcases hit with hop | hop <;> simp [allowed, hop, heq, h, Claim.payer] at ok
    · simp [after, step, ok, h]

theorem no_replay {s : State} {w a : Nat} (h : allowed s ⟨6,w,a,0⟩ = true)
    (es : List Event) (actor n : Nat) :
    let t := (run (after s ⟨6,w,a,0⟩) es).1
    step t ⟨6,actor,a,0⟩ = (t,failed) ∧ step t ⟨5,actor,a,n⟩ = (t,failed) := by
  have c := cancelled_forever es _ (cancel h).2.1
  simp [step, allowed, c, Claim.payer]

def issued (es : List Event) (rs : List Row) := incoming .free es rs + incoming .earned es rs
def held (s : State) := escrow s .free + escrow s .earned
def people (s : State) := liquid s .free + liquid s .earned

theorem issued_bound (s : State) (es : List Event) : issued es (run s es).2 ≤ es.length * cap := by
  induction es generalizing s with
  | nil => simp [issued, incoming]
  | cons e es ih =>
    have one : received .free e (step s e).2 + received .earned e (step s e).2 ≤ cap := by
      by_cases h : e.op = 2
      · have hf : received .free e (step s e).2 = 0 := by simp [received, influx, h]
        rw [hf, Nat.zero_add]
        exact receipts_bound _ _ _
      · have he : received .earned e (step s e).2 = 0 := by simp [received, influx, h]
        rw [he, Nat.add_zero]
        exact receipts_bound _ _ _
    have tail := ih (after s e)
    rw [run_cons, List.length_cons, Nat.succ_mul]
    simp only [issued, incoming, List.zipWith_cons_cons, List.sum_cons] at tail ⊢
    omega

theorem audit (es : List Event) (len : es.length ≤ limit) :
    let s := (run {} es).1
    let rs := (run {} es).2
    let gross := issued es rs
    gross < UInt64.size ∧ gross = people s + held s + s.fees.total + s.withdrawn ∧
    gross - s.withdrawn - s.fees.total - held s = people s := by
  have ub := Nat.le_trans (issued_bound {} es) (Nat.mul_le_mul_right cap len)
  refine ⟨Nat.lt_of_le_of_lt ub (by decide), ?_⟩
  have hf := empty_conservation es .free
  have he := empty_conservation es .earned
  simp [assets, Coins.part, people, held, Coins.total, issued] at hf he ⊢
  omega

end Book
