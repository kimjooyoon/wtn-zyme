import MatchedReceipt

namespace MatchedBridge

open Book

structure View where
  fields : List Fields
  feesFree : Nat
  feesEarned : Nat
  withdrawn : Nat
  deriving DecidableEq

def sample (s : Store) (ids : List Nat) : View :=
  ⟨output s ids,s.snapshot.fees.free,s.snapshot.fees.earned,s.snapshot.withdrawn⟩

def balance (who : Nat) : Event := ⟨0,who,0,0⟩

def View.receipts (v : View) : List Row :=
  v.fields.map fun f =>
    let p := Book.Matched.restore f
    [1,p.free,p.earned,0,0,0,0,0,v.feesFree,v.feesEarned,v.withdrawn]

def Observed (s : Store) (ids : List Nat) (v : View) :=
  Readback s ids v.fields ∧
  run s.snapshot (ids.map balance) = (s.snapshot,v.receipts)

theorem exact_reads (s : Store) (ids : List Nat) (fits : ∀ i ∈ ids, i < limit) :
    run s.snapshot (ids.map balance) = (s.snapshot,(sample s ids).receipts) := by
  induction ids with
  | nil => rfl
  | cons i ids ih =>
    obtain ⟨small,rest⟩ := List.forall_mem_cons.mp fits
    rw [List.map_cons,run_cons,balance,read_balance _ small]
    simp only [after,read_balance _ small,ih rest,sample,View.receipts,output,
      List.map_cons,Book.Matched.lossless]

theorem observed_view {s : Store} {ids : List Nat} {v : View} (fits : ∀ i ∈ ids, i < limit)
    (hit : sample s ids = v) : Observed s ids v := by
  subst v
  exact ⟨readback rfl,exact_reads s ids fits⟩

end MatchedBridge
