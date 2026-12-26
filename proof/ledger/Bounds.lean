import Trace

namespace Book

def Claim.fits : Claim → Prop
  | .missing => True
  | .offered w p => w < UInt16.size ∧ 2 ≤ p.total ∧ p.total ≤ cap
  | .cancelled w => w < UInt16.size

theorem claim_width {c : Claim} (h : c.fits) :
    c.reward.free < UInt32.size ∧ c.reward.earned < UInt32.size := by
  cases c <;> simp [Claim.fits, Claim.reward, Coins.total, cap, UInt32.size] at * <;> omega

theorem fits_step {s : State} (h : ∀ i, (s.claim i).fits) (e : Event) :
    ∀ i, ((after s e).claim i).fits := by
  intro i
  by_cases ok : allowed s e = true
  · by_cases hit : (e.op = 5 ∨ e.op = 6) ∧ e.arg = i
    · obtain ⟨ho,rfl⟩ := hit
      rw [(accepted ok).1]
      rcases ho with ho | ho
      · simp [allowed, ho] at ok
        simp [commit, ho, Claim.fits, take_total]
        exact ⟨ok.1.1, ok.2.1, ok.1.2.2⟩
      · simp [allowed, ho] at ok
        simp [commit, ho, Claim.fits]
        exact ok.1.1
    · rw [claim_local s e (fun ho he => hit ⟨ho,he⟩)]
      exact h i
  · simp [after, step, ok, h]

theorem fits_trace (es : List Event) : ∀ i, ((run {} es).1.claim i).fits := by
  suffices ∀ s : State, (∀ i, (s.claim i).fits) → ∀ i, ((run s es).1.claim i).fits from
    this {} (by intro i; exact True.intro)
  induction es with
  | nil => exact fun _ h => h
  | cons e es ih =>
    intro s h
    rw [run_cons]
    exact ih _ (fits_step h e)

def Coins.fits (p : Coins) := p.free < UInt64.size ∧ p.earned < UInt64.size

theorem coins_bound {p : Coins} (h : ∀ k, p.part k < UInt64.size) : p.fits :=
  ⟨h .free, h .earned⟩

theorem balances_bound {s : State} {i : Nat} (hi : i < limit) (k : Kind) :
    (s.balance i).part k ≤ assets s k := by
  have : (s.balance i).part k ≤ liquid s k := sum_bound (fun j => (s.balance j).part k) hi
  unfold assets
  omega

theorem rewards_bound {s : State} {i : Nat} (hi : i < limit) (k : Kind) :
    (s.claim i).reward.part k ≤ assets s k := by
  have : (s.claim i).reward.part k ≤ escrow s k := sum_bound (fun j => (s.claim j).reward.part k) hi
  unfold assets
  omega

theorem fees_bound (s : State) (k : Kind) : s.fees.part k ≤ assets s k := by
  unfold assets
  omega

theorem withdrawn_bound (s : State) : s.withdrawn ≤ assets s .earned := by
  simp [assets]

def Safe (s : State) := ∀ k, assets s k < UInt64.size

theorem account_safe {s : State} (h : Safe s) {i : Nat} (hi : i < limit) : (s.balance i).fits :=
  coins_bound fun k => Nat.lt_of_le_of_lt (balances_bound hi k) (h k)

theorem reserve_safe {s : State} (h : Safe s) {i : Nat} (hi : i < limit) : (s.claim i).reward.fits :=
  coins_bound fun k => Nat.lt_of_le_of_lt (rewards_bound hi k) (h k)

def ValidRow (r : Row) := r.length = 11 ∧ ∀ n ∈ r, n < UInt64.size

theorem success_safe {s : State} (h : Safe s) {e : Event}
    (hw : e.who < limit) (ha : e.arg < limit) : ValidRow (success s e) := by
  have hf : s.fees.fits := coins_bound fun k => Nat.lt_of_le_of_lt (fees_bound s k) (h k)
  have hv := Nat.lt_of_le_of_lt (withdrawn_bound s) (h .earned)
  have hp := account_safe h hw
  have hq := account_safe h ha
  have hc := reserve_safe h ha
  have phase : (s.claim e.arg).phase < UInt64.size := by cases s.claim e.arg <;> simp [Claim.phase, UInt64.size]
  unfold success
  split <;> split <;> simp [ValidRow, hp.1, hp.2, hq.1, hq.2, hc.1, hc.2, phase, hf.1, hf.2, hv,
    show 1 < UInt64.size by decide] <;> decide

theorem step_safe (s : State) (e : Event) (h : Safe (after s e)) : ValidRow (step s e).2 := by
  by_cases ok : allowed s e = true
  · rw [(accepted ok).2]
    simp [allowed] at ok
    exact success_safe h ok.1.1 ok.1.2.1
  · rw [(failed_iff s e).mpr (by simpa using ok)]
    unfold ValidRow failed
    decide

theorem trace_safe {s : State} {b : Nat} (h : Bounded s b) (es : List Event)
    (bound : b + es.length * cap < UInt64.size) : ∀ r ∈ (run s es).2, ValidRow r := by
  induction es generalizing s b with
  | nil => simp
  | cons e es ih =>
    rw [List.length_cons, Nat.succ_mul, ← Nat.add_assoc, Nat.add_right_comm] at bound
    rw [run_cons]
    have next := step_bound h e
    have safe : Safe (after s e) := fun k => Nat.lt_of_le_of_lt (next k) (by omega)
    exact List.forall_mem_cons.mpr ⟨step_safe s e safe, ih next bound⟩

theorem frame_safe (es : List Event) (len : es.length ≤ limit) :
    Safe (run {} es).1 ∧ (run {} es).2.length = es.length ∧
      ∀ r ∈ (run {} es).2, ValidRow r := by
  have max : 0 + es.length * cap < UInt64.size :=
    Nat.lt_of_le_of_lt (Nat.add_le_add_left (Nat.mul_le_mul_right cap len) 0) (by decide)
  exact ⟨fun k => Nat.lt_of_le_of_lt (run_bound initial_bound es k) max,
    row_count _ _, trace_safe initial_bound es max⟩

end Book
