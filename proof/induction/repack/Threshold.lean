import Mixed

namespace Repack.Codec

open Book

def bump (j : Nat) := if j = 0 then 0 else j + 1

theorem firstStep (s : State) (e : Event) (es : List Event) :
    (settle s (e :: es)).2 =
    if allowed s e then bump (settle (after s e) es).2 else 1 := by
  cases h : allowed s e with
  | false =>
    have bad := (failed_iff s e).mpr h
    simp [settle,run_cons,bad]
  | true =>
    have good : (step s e).2 ≠ failed := by simp [failed_iff,h]
    simp only [settle,run_cons,List.mem_cons,Ne.symm good,false_or,ite_true,
      List.idxOf_cons,beq_iff_eq,good,ite_false,bump]
    split <;> simp

def transfer : Event := ⟨7,0,1,21⟩
def cash : Event := ⟨4,0,0,3⟩

theorem funded (s : State) (h : (s.balance 0).free = 0) :
    allowed s transfer = true ↔ 21 ≤ (s.balance 0).earned := by
  simp [transfer,allowed,h,Coins.total,Book.cap,limit]

theorem charge (s : State) (fees : Coins) : (s.charge fees).balance 0 = s.balance 0 := rfl

theorem withdraw (s : State) (v : Nat) : (s.cashout v).balance 0 = s.balance 0 := rfl

theorem transferred (s : State) (h : (s.balance 0).free = 0)
    (ok : allowed s transfer = true) :
    (after s transfer).balance 0 = ⟨0,(s.balance 0).earned - 21⟩ := by
  rw [(accepted ok).1]
  simp [transfer,commit,charge,h,minus,Book.take]

theorem cashed (s : State) (ok : allowed s cash = true) :
    (after s cash).balance 0 = ⟨(s.balance 0).free,(s.balance 0).earned - 3⟩ := by
  rw [(accepted ok).1]
  simp [cash,commit,withdraw,minus]

def predict (v n : Nat) :=
  if 24*n ≤ v then 0 else 2*(v/24) + if v%24 < 21 then 1 else 2

theorem threshold (s : State) (n : Nat) (h : (s.balance 0).free = 0) :
    (settle s (Pattern.copies [transfer,cash] n)).2 =
      predict (s.balance 0).earned n := by
  induction n generalizing s with
  | zero => simp [predict,settle,Pattern.copies]
  | succ n ih =>
    rw [Pattern.copies,List.cons_append,List.cons_append,List.nil_append,firstStep]
    by_cases yes : allowed s transfer = true
    · have funds := (funded s h).mp yes
      have next := transferred s h yes
      rw [ite_eq_left yes,firstStep]
      have ready : allowed (after s transfer) cash = true ↔ 24 ≤ (s.balance 0).earned := by
        simp [allowed,cash,next,Book.cap,limit]
        omega
      by_cases ok : allowed (after s transfer) cash = true
      · have enough := ready.mp ok
        have afterCash := cashed (after s transfer) ok
        rw [next] at afterCash
        rw [ite_eq_left ok,ih _ (by rw [afterCash]),afterCash]
        simp only [predict,bump]
        repeat' first | omega | split
      · rw [ite_eq_right ok]
        rw [ready] at ok
        simp only [predict,bump]
        repeat' first | omega | split
    · rw [ite_eq_right yes]
      rw [funded s h] at yes
      simp only [predict]
      repeat' first | omega | split

def refusal (v n : Nat) :=
  if 24*n ≤ v then 0 else 2*(v/24) + if v%24 < 21 then 2 else 3

theorem predicted (s : State) (d n : Nat) (h : (s.balance 0).free = 0)
    (lo : 0 < d) (hi : d ≤ Book.cap) :
    (settle s (payments 0 d n)).2 = refusal ((s.balance 0).earned + d) n := by
  let dep : Event := ⟨2,0,0,d⟩
  have yes : allowed s dep = true := by simp [allowed,dep,limit,lo,hi]
  have funds : (after s dep).balance 0 = ⟨0,(s.balance 0).earned + d⟩ := by
    rw [(accepted yes).1]
    simp [dep,commit,plus,h]
  change (settle s (dep :: Pattern.copies [transfer,cash] n)).2 = _
  rw [firstStep,ite_eq_left yes,threshold _ _ (by rw [funds]),funds]
  simp only [bump,predict,refusal]
  repeat' first | omega | split

theorem shortfall (s : State) (d n : Nat) (h : (s.balance 0).free = 0)
    (lo : 0 < d) (hi : d ≤ Book.cap) (short : (s.balance 0).earned + d < 24*n) :
    settle s (payments 0 d n) = (s,refusal ((s.balance 0).earned + d) n) := by
  have idx := predicted s d n h lo hi
  have pos : refusal ((s.balance 0).earned + d) n ≠ 0 := by
    rw [refusal,ite_eq_right (Nat.not_le.mpr short)]
    split <;> omega
  unfold settle at idx ⊢
  generalize run s (payments 0 d n) = out at idx ⊢
  obtain ⟨t,rows⟩ := out
  dsimp only at idx ⊢
  by_cases bad : failed ∈ rows
  · rw [ite_eq_left bad] at idx ⊢
    exact congrArg (Prod.mk s) idx
  · rw [ite_eq_right bad] at idx
    exact False.elim (pos idx.symm)

def fixture (d : UInt64) := emit accounts 0 (batch 0 d 7)

def baseline : List Nat := [0,0,19,285,4,28,48]

theorem sameLayout :
    (fixture 188).offsets = (fixture 190).offsets ∧
    (fixture 190).offsets = (fixture 192).offsets ∧
    (fixture 188).data.length = (fixture 190).data.length ∧
    (fixture 190).data.length = (fixture 192).data.length ∧
    (fixture 188).data ≠ (fixture 190).data ∧
    (fixture 190).data ≠ (fixture 192).data := by decide +kernel

theorem differentReceipts :
    sample baseline 0 188 8 = (16,baseline) ∧ sample baseline 0 190 8 = (17,baseline) ∧
    sample baseline 0 192 8 = (0,[0,0,19,437,4,44,72]) := by decide +kernel

theorem cannotReuse :
    ¬ ∃ f : List Mark → List Nat → Nat,
      ∀ d : UInt64, f (fixture d).offsets (sample baseline 0 d.toNat 8).2 =
        (sample baseline 0 d.toNat 8).1 := by
  rintro ⟨f,h⟩
  have x := h 188
  have y := h 190
  change f _ (sample baseline 0 188 8).2 = (sample baseline 0 188 8).1 at x
  change f _ (sample baseline 0 190 8).2 = (sample baseline 0 190 8).1 at y
  rw [sameLayout.1,differentReceipts.1] at x
  rw [differentReceipts.2.1] at y
  exact (by decide : (16 : Nat) ≠ 17) (x.symm.trans y)

end Repack.Codec

run_cmd Rewards.audit [``Repack.Codec.firstStep,``Repack.Codec.funded,
  ``Repack.Codec.charge,``Repack.Codec.withdraw,``Repack.Codec.transferred,``Repack.Codec.cashed,``Repack.Codec.threshold,
  ``Repack.Codec.predicted,``Repack.Codec.shortfall,``Repack.Codec.sameLayout,
  ``Repack.Codec.differentReceipts,``Repack.Codec.cannotReuse]
