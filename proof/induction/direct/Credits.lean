import Direct

namespace Adaptive.Direct

open Book

def creditCell (total : Nat) (e : Event) : Nat × Row :=
  let valid := decide (e.who ≤ 65535 ∧ e.arg = 0 ∧ 1 ≤ e.n ∧ e.n ≤ 1000000000)
  let next := if valid then total + e.n else total
  (next,[valid.toNat,next,next,0,0,0,0,1])

def credits (mask total idx : Nat) (last : Row) : List Event → Answer
  | [] => .inr (⟨[],last,idx⟩,[])
  | e :: es =>
    if gate mask e then
      let (next,r) := creditCell total e
      (credits mask next (idx+1) r es).map id fun t => (t.1,⟨idx,e,r⟩ :: t.2)
    else .inl (26,idx)

theorem credit_cell (total : Nat) (e : Event) :
    creditCell total e = Adaptive.projected total e := by
  have bounds : decide (e.who ≤ 65535 ∧ e.arg = 0 ∧ 1 ≤ e.n ∧ e.n ≤ 1000000000) =
      accepts e := by
    apply Bool.eq_iff_iff.mpr
    simp only [decide_eq_true_eq,accepts,limit,cap]
    omega
  simp only [creditCell,bounds]
  rfl

theorem fuse (mask total idx : Nat) (last : Row) (xs : List Event) :
    observe (drive Adaptive.projected (bypass mask) total ⟨[],last,idx⟩ xs) =
      credits mask total idx last xs := by
  induction xs generalizing total idx last with
  | nil => rfl
  | cons e es ih =>
    cases g : gate mask e
    · simp [drive,bypass,g,credits,observe]
    · simp only [drive,bypass,g,ite_true,Control.receive,ite_self,credits,credit_cell]
      rw [← ih]
      cases drive Adaptive.projected (bypass mask) (Adaptive.projected total e).1
        ⟨[],(Adaptive.projected total e).2,idx+1⟩ es <;> rfl

theorem fused {q : Zyme.Packet} {width : Nat} {seed : Row} {mask : Nat}
    (valid : Zyme.check q = some ()) (hot : detects q width seed mask = true)
    (hm : mask = 4 ∨ mask = 8 ∨ mask = 12)
    {xs : List Event} (safe : admissible xs = true) :
    Snapshot q mask seed (xs.map wire) (credits mask 0 0 [] xs) audited audited := by
  have fit : xs.all Event.fits = true := (Bool.and_eq_true_iff.mp safe).2
  obtain ⟨_,rfl,_,same⟩ := direct valid hot
  have eq := same _ Adaptive.projected 0 [] 0 xs fit
  apply audit_case _ _ _ _ _ valid hm
  exact (congrArg observe eq.2.2).trans (fuse _ _ _ _ _)

end Adaptive.Direct
