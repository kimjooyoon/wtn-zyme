import Frame

namespace Book

def visible (c : Claim) := (c.phase, c.reward, c.payer)

structure Aligned (s t : State) : Prop where
  balances : ∀ i, s.balance i = t.balance i
  offers : ∀ i, visible (s.claim i) = visible (t.claim i)
  fees : s.fees = t.fees
  paid : s.withdrawn = t.withdrawn

variable {s t : State}

theorem Aligned.put (h : Aligned s t) (i : Nat) (p : Coins) :
    Aligned (s.put i p) (t.put i p) := by
  refine ⟨fun j => ?_, h.offers, h.fees, h.paid⟩
  simp [h.balances]

theorem Aligned.save (h : Aligned s t) (i : Nat) (p : Claim) :
    Aligned (s.save i p) (t.save i p) := by
  refine ⟨h.balances, fun j => ?_, h.fees, h.paid⟩
  by_cases hi : i = j <;> simp [hi, h.offers]

theorem Aligned.reward (h : Aligned s t) (i : Nat) :
    (s.claim i).reward = (t.claim i).reward := congrArg (·.2.1) (h.offers i)

theorem Aligned.accepts (h : Aligned s t) (e : Event) :
    allowed s e = allowed t e := by
  have hm : s.claim e.arg = .missing ↔ t.claim e.arg = .missing := by
    have hp : (s.claim e.arg).phase = (t.claim e.arg).phase := congrArg Prod.fst (h.offers e.arg)
    cases hs : s.claim e.arg <;> cases ht : t.claim e.arg <;> simp_all [Claim.phase]
  have ho : (s.claim e.arg).payer = (t.claim e.arg).payer := congrArg (·.2.2) (h.offers e.arg)
  simp only [allowed, h.balances, hm, ho]

theorem Aligned.commit (h : Aligned s t) (e : Event) :
    Aligned (Book.commit s e) (Book.commit t e) := by
  simp only [Book.commit, h.balances, h.reward]
  split
  · exact h.put _ _
  · exact h.put _ _
  · have cash (u v : State) (a : Aligned u v) (n : Nat) : Aligned (u.cashout n) (v.cashout n) :=
      ⟨a.balances, a.offers, a.fees, congrArg (· + n) a.paid⟩
    exact cash _ _ (h.put _ _) _
  · exact (h.put _ _).save _ _
  · exact (h.put _ _).save _ _
  · have charge (u v : State) (a : Aligned u v) (f : Coins) : Aligned (u.charge f) (v.charge f) :=
      ⟨a.balances, a.offers, congrArg (plus · f) a.fees, a.paid⟩
    exact charge _ _ ((h.put _ _).put _ _) _
  · exact h

theorem Aligned.reply (h : Aligned s t) (e : Event) :
    success s e = success t e := by
  have ph : (s.claim e.arg).phase = (t.claim e.arg).phase := congrArg Prod.fst (h.offers e.arg)
  simp only [success, h.balances, h.fees, h.paid]
  split <;> simp [ph, h.reward]

def retire (s : State) (i : Nat) :=
  if (s.claim i).phase = 2 then s.save i (.cancelled 0) else s

theorem Aligned.retire (h : Aligned s t) (i : Nat) : Aligned s (Book.retire t i) := by
  unfold Book.retire
  split
  · rename_i ok
    refine ⟨h.balances, fun j => ?_, h.fees, h.paid⟩
    rw [h.offers, claim_save]
    split
    · subst j
      cases he : t.claim i <;> simp_all [Claim.phase, visible, Claim.reward, Claim.payer]
    · rfl
  · exact h

def compactRun (s : State) : List Event → List Row
  | [] => []
  | e :: es => (step s e).2 :: compactRun (retire (after s e) e.arg) es

theorem retirement_sound (h : Aligned s t) (es : List Event) :
    (run s es).2 = compactRun t es := by
  induction es generalizing s t with
  | nil => rfl
  | cons e es ih =>
    rw [run_cons, compactRun]
    have next : Aligned (after s e) (after t e) := by
      simp only [after, step, h.accepts]
      split
      · exact h.commit _
      · exact h
    have eq : (step s e).2 = (step t e).2 := by
      simp only [step, h.accepts]
      split
      · exact (h.commit e).reply e
      · rfl
    simp only [eq, ih (next.retire e.arg)]

theorem compact_empty (es : List Event) : (run {} es).2 = compactRun {} es :=
  retirement_sound ⟨fun _ => rfl, fun _ => rfl, rfl, rfl⟩ es

abbrev Small := Fin 4294967296
def escape : Small × Small := (4294967295, 4294967295)
def pack (p stale : Coins) : (Small × Small) × Coins :=
  if h : p.free < 4294967295 ∧ p.earned < 4294967295 then
    ((⟨p.free, by omega⟩, ⟨p.earned, by omega⟩), stale)
  else (escape, p)

def unpack (p : (Small × Small) × Coins) : Coins :=
  if p.1 = escape then p.2 else ⟨p.1.1.val, p.1.2.val⟩

theorem unpack_pack (p stale : Coins) : unpack (pack p stale) = p := by
  unfold pack
  split
  · rename_i h
    unfold unpack
    split
    · rename_i he
      have eq : p.free = 4294967295 := congrArg (fun t : Small × Small => t.1.val) he
      omega
    · rfl
  · simp [unpack]

def marked (frontier : Nat) (bits : Nat → Prop) (k : Nat) := k < frontier ∨ bits k

theorem mark_gap (frontier i k : Nat) (bits : Nat → Prop) :
    marked frontier (fun j => j = i ∨ bits j) k ↔ k = i ∨ marked frontier bits k := by
  unfold marked
  grind

theorem mark_prefix (frontier stop k : Nat) (bits : Nat → Prop)
    (advanced : frontier < stop) (span : ∀ j, frontier < j → j < stop → bits j) :
    marked stop bits k ↔ k = frontier ∨ marked frontier bits k := by
  unfold marked
  by_cases h : frontier < k ∧ k < stop
  · simp [span k h.1 h.2]
  · by_cases hb : bits k <;> simp [hb] <;> omega

end Book
