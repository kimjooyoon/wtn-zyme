import Book

namespace Book

variable {s : State} {w a n k : Nat} {e : Event}

theorem read_balance (s : State) (h : w < limit) :
    step s ⟨0,w,0,0⟩ = (s, [1,(s.balance w).free,(s.balance w).earned,0,0,0,0,0,
      s.fees.free,s.fees.earned,s.withdrawn]) := by
  simp [step, allowed, h, commit, success, Claim.phase, Claim.reward]

theorem read_claim (s : State) (hw : w < limit) (ha : a < limit) :
    step s ⟨1,w,a,0⟩ = (s, [1,(s.balance w).free,(s.balance w).earned,
      (s.claim a).phase,(s.claim a).reward.free,(s.claim a).reward.earned,0,0,
      s.fees.free,s.fees.earned,s.withdrawn]) := by
  simp [step, allowed, hw, ha, commit, success]

theorem deposit (h : allowed s ⟨2,w,a,n⟩ = true) :
    (after s ⟨2,w,a,n⟩).balance w = ⟨(s.balance w).free,(s.balance w).earned + n⟩ := by
  simp [(accepted h).1, commit, plus]

theorem grant (h : allowed s ⟨3,w,a,n⟩ = true) :
    (after s ⟨3,w,a,n⟩).balance w = ⟨(s.balance w).free + n,(s.balance w).earned⟩ := by
  simp [(accepted h).1, commit, plus]

theorem withdraw (h : allowed s ⟨4,w,a,n⟩ = true) :
    let t := after s ⟨4,w,a,n⟩
    (t.balance w).free = (s.balance w).free ∧ (t.balance w).earned + n = (s.balance w).earned ∧
    t.withdrawn = s.withdrawn + n := by
  rw [(accepted h).1]
  simp [allowed] at h
  simp [commit, State.cashout, State.balance, State.put, minus] at *
  omega

theorem offer (h : allowed s ⟨5,w,a,n⟩ = true) :
    let t := after s ⟨5,w,a,n⟩
    let d := take (s.balance w) n
    t.balance w = minus (s.balance w) d ∧ t.claim a = .offered w d ∧
    (t.balance w).total + n = (s.balance w).total ∧ (t.claim a).reward.total = n := by
  rw [(accepted h).1]
  simp [allowed] at h
  simp [commit, Claim.reward, take_total]
  obtain ⟨hf, he⟩ := take_valid h.2.2.2
  have ht := take_total (s.balance w) n
  simp only [Coins.total, minus] at ht ⊢
  omega

theorem cancel_iff :
    allowed s ⟨6,w,a,n⟩ = true ↔
      w < limit ∧ a < limit ∧ n = 0 ∧ ∃ d, s.claim a = .offered w d := by
  cases h : s.claim a <;> simp [allowed, h, Claim.payer] <;> omega

theorem cancel (h : allowed s ⟨6,w,a,n⟩ = true) :
    let t := after s ⟨6,w,a,n⟩
    t.balance w = plus (s.balance w) (s.claim a).reward ∧
    t.claim a = .cancelled w ∧ (t.claim a).reward = {} ∧
    (∀ u, allowed t ⟨6,u,a,0⟩ = false) ∧ (∀ u m, allowed t ⟨5,u,a,m⟩ = false) := by
  rw [(accepted h).1]
  simp [commit, Claim.reward, allowed, Claim.payer]

theorem pay (h : allowed s ⟨7,w,a,n⟩ = true) :
    let t := after s ⟨7,w,a,n⟩
    let d := take (s.balance w) n
    let f := take d (fee n)
    t.balance w = minus (s.balance w) d ∧
    t.balance a = plus (s.balance a) (minus d f) ∧ t.fees = plus s.fees f ∧
    (t.balance w).total + n = (s.balance w).total ∧
    (t.balance a).total + fee n = (s.balance a).total + n ∧ t.fees.total = s.fees.total + fee n := by
  rw [(accepted h).1]
  simp [allowed] at h
  have ne := Ne.symm h.2.2.1
  have hd := take_total (s.balance w) n
  have hf := take_total (take (s.balance w) n) (fee n)
  obtain ⟨d1,d2⟩ := take_valid h.2.2.2
  obtain ⟨f1,f2⟩ := take_valid (show fee n ≤ (take (s.balance w) n).total by
    rw [hd]; exact (fee_ceiling n).2.2.1)
  simp [commit, State.balance, State.put, State.charge, plus, minus, Coins.total, Std.TreeMap.getD_insert, ne] at *
  omega

theorem offer_cancel (h : allowed s ⟨5,w,a,n⟩ = true) :
    let t := after s ⟨5,w,a,n⟩
    let u := after t ⟨6,w,a,0⟩
    allowed t ⟨6,w,a,0⟩ = true ∧ u.balance w = s.balance w ∧ u.claim a = .cancelled w := by
  have ok := h
  simp [allowed] at ok
  obtain ⟨b,c,_⟩ := offer h
  have valid : allowed (after s ⟨5,w,a,n⟩) ⟨6,w,a,0⟩ = true :=
    cancel_iff.mpr ⟨ok.1.1,ok.1.2.1,rfl,_,c⟩
  refine ⟨valid, ?_, (cancel valid).2.1⟩
  simpa [b, c, Claim.reward, refund ok.2.2.2] using (cancel valid).1

theorem account_local (s : State) (e : Event) (hw : e.who ≠ k) (ha : e.op = 7 → e.arg ≠ k) :
    (after s e).balance k = s.balance k := by
  unfold after step
  split
  · simp only [commit]
    split <;> simp_all [Std.TreeMap.getD_insert, State.balance, State.put, State.save, State.charge, State.cashout]
  · rfl

theorem claim_local (s : State) (e : Event) (ha : e.op = 5 ∨ e.op = 6 → e.arg ≠ k) :
    (after s e).claim k = s.claim k := by
  unfold after step
  split
  · simp only [commit]
    split <;> simp_all [Std.TreeMap.getD_insert, State.claim, State.put, State.save, State.charge, State.cashout]
  · rfl

theorem totals_local (s : State) (e : Event) :
    (e.op ≠ 7 → (after s e).fees = s.fees) ∧ (e.op ≠ 4 → (after s e).withdrawn = s.withdrawn) := by
  unfold after step
  split
  · simp only [commit]
    split <;> simp_all [State.put, State.save, State.charge, State.cashout]
  · exact ⟨fun _ => rfl, fun _ => rfl⟩

end Book
