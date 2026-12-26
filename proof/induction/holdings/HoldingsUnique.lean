import HoldingsRead

namespace Holdings

open Book

variable {s t : State} {x y : Walk}

theorem same_receipts {a : Nat} {rs ts : List Reply}
    (pages : rs.map Reply.result = ts.map Reply.result)
    (keys : rs.map (fun r => some r.cursor) = ts.map (fun r => some r.cursor))
    (left : ∀ r ∈ rs, r.cursor < limit ∧ r.purse = s.balance a)
    (right : ∀ r ∈ ts, r.cursor < limit ∧ r.purse = s.balance a) : rs = ts := by
  induction rs generalizing ts with
  | nil => simpa using pages.symm
  | cons r rs ih =>
    cases ts with
    | nil => contradiction
    | cons q ts =>
      simp only [List.map_cons,List.cons.injEq,Option.some.injEq] at pages keys
      obtain ⟨first,rest⟩ := List.forall_mem_cons.mp left
      obtain ⟨other,tail⟩ := List.forall_mem_cons.mp right
      have same : r.purse = q.purse := first.2.trans other.2.symm
      have eq : r = q := by
        cases r
        cases q
        exact (Reply.mk.injEq _ _ _ _ _ _).mpr ⟨keys.1,same,pages.1⟩
      rw [eq,ih pages.2 keys.2 rest tail]

theorem unique (left : Exact s x) (right : Exact s y)
    (actor : x.actor = y.actor) (first : x.start = y.start) : x.receipts = y.receipts := by
  have parts : x.parts = y.parts := right.unique _ (by rw [← actor,← first]; exact left.pages)
  have keys := left.follow
  unfold Walk.links at keys
  rw [parts,first,right.follow] at keys
  apply same_receipts parts (List.append_cancel_right keys.symm) left.balances
  rw [actor]
  exact right.balances

theorem reject_change (align : Aligned s t) (pass : x.checked s = true)
    (actor : x.actor = y.actor) (first : x.start = y.start) (changed : x.receipts ≠ y.receipts) :
    y.checked t = false := by
  apply Bool.eq_false_iff.mpr
  intro yes
  rw [← aligned_reads align] at yes
  exact changed (unique (verified pass) (verified yes) actor first)

end Holdings
