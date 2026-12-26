import Spend
import Transitions

namespace Snapshot

open Zyme

theorem snapshot_exact {src : List Nat} {code roots : Rows} (valid : accepted src code roots = true)
    (ρ : Inputs) (has : UInt64) :
    run ρ has src = packed ρ has code roots ∧
    includePrice (ρ 0) (ρ 1) (packed ρ has code roots) =
      Grouped.spend ((ρ 0).toNat,(ρ 1).toNat) (ρ 2).toNat has.toNat := by
  obtain ⟨eq,_,p⟩ := compiled valid ρ has
  refine ⟨eq,?_⟩
  rw [p,← read_slot,concrete_quote,spend_exact]

def inject (cost stake earned : UInt64) : Inputs :=
  fun i => if i = 0 then cost else if i = 1 then stake else earned

def priced (p : Grouped.Pair) (earned has : UInt64) :=
  let cost := UInt64.ofNat p.1
  let stake := UInt64.ofNat p.2
  includePrice cost stake (evalDag (provide (inject cost stake earned) 3 has) lowered)

theorem priced_exact {p : Grouped.Pair} (fits : Grouped.fits p) (earned has : UInt64) :
    priced p earned has = Grouped.spend p earned.toNat has.toNat := by
  rw [priced,← read_slot,concrete_quote]
  change includePrice _ _ (computeQuote (UInt64.ofNat p.1) (UInt64.ofNat p.2) earned has) = _
  rw [spend_exact,UInt64.toNat_ofNat_of_lt' fits.1,UInt64.toNat_ofNat_of_lt' fits.2]

theorem grouped (xs : List Grouped.Item) (earned has : UInt64) :
    (Grouped.run (0,0) xs).bind (fun p => priced p earned has) =
      if Grouped.fits (Grouped.total (0,0) xs) then
        Grouped.spend (Grouped.total (0,0) xs) earned.toNat has.toNat else none := by
  rw [Grouped.exact_run _ _ (by decide)]
  split
  · rename_i h
    exact priced_exact h _ _
  · rfl

theorem offer_quote {s : Book.State} {who id cost stake : Nat}
    (offer : Book.allowed s ⟨5,who,id,cost⟩ = true)
    (amount : cost + stake < Grouped.limit)
    (funds : (s.balance who).total < Grouped.limit) :
    let p := s.balance who
    let t := Book.after s ⟨5,who,id,cost⟩
    let d := (t.claim id).reward
    priced (cost,stake) (UInt64.ofNat p.earned) (UInt64.ofNat p.total) =
      some [cost,stake,p.total,cost + stake - p.total,1,d.free,d.earned] ∧
    Book.plus (t.balance who) d = p := by
  have covered : cost ≤ (s.balance who).total := by
    simp [Book.allowed] at offer
    exact offer.2.2.2
  have he : (s.balance who).earned ≤ (s.balance who).total := Nat.le_add_left _ _
  have fits : Grouped.fits (cost,stake) := by unfold Grouped.fits; dsimp; omega
  obtain ⟨bal,claim,_⟩ := Book.offer offer
  dsimp only
  rw [priced_exact fits,UInt64.toNat_ofNat_of_lt' funds,
    UInt64.toNat_ofNat_of_lt' (Nat.lt_of_le_of_lt he funds),claim,bal]
  refine ⟨?_,Book.refund covered⟩
  simp only [Grouped.spend,amount,he,and_self,ite_true,ge_iff_le,covered]
  simp only [Book.Claim.reward,
    Book.take,Book.Coins.total,Nat.add_sub_cancel]

theorem partial_cover :
    priced (9,4) 3 10 = some [9,4,10,3,1,7,2] := by
  rw [priced_exact (by decide)]
  decide +kernel

end Snapshot
