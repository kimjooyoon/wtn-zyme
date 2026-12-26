import Rewards
import Frame

namespace RewardFlow

open Book Rewards

def selected (s : Journal) : List Evidence → List Evidence
  | [] => []
  | e :: es =>
    let tail := selected (record s e) es
    if verdict s e = 0 then e :: tail else tail

def events (xs : List Evidence) := xs.map fun e => e.p.event
def keys (xs : List Evidence) := xs.map fun e => e.p.key
def rows (xs : List Evidence) := xs.map Evidence.row

theorem replay_rows (s : Journal) (es : List Evidence) :
    run s.book (events (selected s es)) = ((replay s es).book,rows (selected s es)) := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    change _ = ((replay (record s e) es).book,_)
    rw [selected]
    by_cases h : verdict s e = 0
    · obtain ⟨book,_,row⟩ := admission h
      rw [ite_eq_left h]
      change run s.book (e.p.event :: events _) = (_,e.row :: rows _)
      rw [run_cons,←book,row,ih]
    · rw [ite_eq_right h,rejection h]
      exact ih s

theorem history (s : Journal) (es : List Evidence) :
    (replay s es).history = ((selected s es).map Evidence.p).reverse ++ s.history := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    change (replay (record s e) es).history = _
    rw [ih,selected]
    by_cases h : verdict s e = 0
    · simp [h,(admission h).2.1]
    · simp [h,rejection h]

theorem ledger_keys (s : Journal) (es : List Evidence) :
    (replay s es).keys = (keys (selected s es)).reverse ++ s.keys := by
  simp [Journal.keys,history,keys,Function.comp_def]

theorem no_duplicates (s : Journal) (es : List Evidence) (init : s.keys.Nodup) :
    (keys (selected s es)).reverse.Nodup ∧
    ∀ k ∈ keys (selected s es), k ∉ s.keys := by
  have h := Rewards.unique s es init
  rw [ledger_keys,List.nodup_append] at h
  exact ⟨h.1,fun k seen old => h.2.2 k (List.mem_reverse.mpr seen) k old rfl⟩

theorem witnessed {e : Evidence} (s : Journal) (es : List Evidence) (h : e ∈ selected s es) :
    ∃ t, verdict t e = 0 := by
  induction es generalizing s with
  | nil => simp [selected] at h
  | cons x xs ih =>
    rw [selected] at h
    split at h
    · rename_i ok
      rcases List.mem_cons.mp h with rfl | tail
      · exact ⟨s,ok⟩
      · exact ih _ tail
    · exact ih _ h

theorem fits {e : Evidence} (s : Journal) (es : List Evidence) (h : e ∈ selected s es) :
    e.p.event.fits = true := by
  obtain ⟨t,ok⟩ := witnessed s es h
  have allowedPay := ((valid t e).mp ok).2.2.2.2.2.1
  simp [allowed,Payment.event,limit,cap] at allowedPay
  simp [Event.fits,Payment.event,UInt64.size]
  have bounds := of_decide_eq_true allowedPay.1
  omega

def recover (key : Nat × Nat) (e : Event) : Payment :=
  ⟨key.1,key.2,1,e.who,e.arg,e.n,fee e.n,e.n - fee e.n⟩

theorem recover_one {s : Journal} {e : Evidence} (h : verdict s e = 0) :
    recover e.p.key e.p.event = e.p := by
  have given := (authorized h).2.2.1
  have amount := ((valid s e).mp h).2.2.2.2.1
  simp only [apportioned,decide_eq_true_eq] at amount
  have net : e.p.gross - e.p.charge = e.p.net := by omega
  simp only [recover,Payment.key,Payment.event,net,←amount.1,←given]

theorem recover_all (s : Journal) (es : List Evidence) :
    List.zipWith recover (keys (selected s es)) (events (selected s es)) =
      (selected s es).map Evidence.p := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    rw [selected]
    split
    · rename_i ok
      change recover e.p.key e.p.event :: List.zipWith recover (keys _) (events _) = e.p :: _
      rw [recover_one ok,ih]
    · apply ih

theorem identity (s t : Journal) (es fs : List Evidence)
    (k : keys (selected s es) = keys (selected t fs))
    (v : events (selected s es) = events (selected t fs)) :
    (selected s es).map Evidence.p = (selected t fs).map Evidence.p := by
  rw [←recover_all,←recover_all,k,v]

theorem erasure (p : Payment) (other : Nat) (diff : other ≠ p.receipt) :
    let q := {p with receipt := other}
    p.event = q.event ∧ p.key ≠ q.key ∧ ∀ s : State, step s p.event = step s q.event := by
  exact ⟨rfl,fun h => diff (congrArg Prod.snd h.symm),fun _ => rfl⟩

def initial (source : Nat) (pre : List Event) : Journal :=
  ⟨source,(run {} pre).1,[]⟩

def batch (source : Nat) (pre : List Event) (es : List Evidence) :=
  pre ++ events (selected (initial source pre) es)

def expected (source : Nat) (pre : List Event) (es : List Evidence) :=
  (run {} pre).2 ++ rows (selected (initial source pre) es)

theorem projected (source : Nat) (pre : List Event) (es : List Evidence) :
    run {} (batch source pre es) =
      ((replay (initial source pre) es).book,expected source pre es) := by
  unfold batch expected
  rw [run_append]
  have h := replay_rows (initial source pre) es
  rw [show (initial source pre).book = (run {} pre).1 from rfl] at h
  rw [h]

theorem conserve (source : Nat) (pre : List Event) (es : List Evidence) (k : Kind) :
    assets (run {} (batch source pre es)).1 k = assets (run {} pre).1 k := by
  rw [projected]
  exact preserved (initial source pre) es k

end RewardFlow
