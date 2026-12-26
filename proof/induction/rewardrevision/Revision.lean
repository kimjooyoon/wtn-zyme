import ResumeWire
import MatchedDecision

namespace RewardRevision

open Book Rewards RewardFlow RewardResume Octets

def approved (c : Capture) (bs : Bytes) (e : Evidence) : Bool :=
  (openBytes c bs).any fun j => decide (verdict j e = 0)

def propose (a : Authority) (s : Store) (c : Capture) (bs : Bytes) (e : Evidence) :=
  if approved c bs e then Matched.append a s (log c) [e.p.event] else (s,false)

variable {a : Authority} {s : Store} {c : Capture} {bs : Bytes} {e : Evidence}

theorem local_check (ok : c.checked = true) (base : transfers c.pre = []) :
    approved c bs e = true ↔ (∀ x ∈ pack c.source c.ids, x < UInt64.size) ∧
      bs = wire c ∧ verdict c.final e = 0 := by
  rw [approved,Option.any_eq_true]
  constructor
  · rintro ⟨j,h,v⟩
    obtain ⟨fit,same,rfl⟩ := (precise ok base _ _).mp h
    exact ⟨fit,same,of_decide_eq_true v⟩
  · rintro ⟨fit,same,v⟩
    exact ⟨_,(precise ok base _ _).mpr ⟨fit,same,rfl⟩,decide_eq_true v⟩

theorem unchanged (no : (propose a s c bs e).2 = false) :
    propose a s c bs e = (s,false) := by
  unfold propose Matched.append at no ⊢
  split
  · split <;> simp_all
  · rfl

theorem stale (old : log c ≠ s.log) : propose a s c bs e = (s,false) := by
  have no : ¬ Matched.admit a s (log c) [e.p.event] := fun h => old h.1
  simp [propose,Matched.append,no]

theorem stale_index (old : log c ≠ s.log)
    (scope : MatchedBridge.Within a s.balance s.writes [e.p.event]) :
    MatchedBridge.refusal a s (log c) [e.p.event] = some (19,0) :=
  MatchedBridge.stale_version (by simp) scope old

theorem duplicate (ok : c.checked = true) (base : transfers c.pre = [])
    (seen : e.p.key ∈ c.ids) : propose a s c bs e = (s,false) := by
  have known : e.p.key ∈ c.final.keys := by
    unfold Capture.final
    rw [ledger_keys]
    exact List.mem_append_left _ (List.mem_reverse.mpr
      ((of_decide_eq_true ok).2.2.2.2.1 ▸ seen))
  have no : approved c bs e ≠ true := fun h =>
    ((valid _ _).mp ((local_check ok base).mp h).2.2).2.1 known
  simp [propose,no]

theorem accepted (yes : (propose a s c bs e).2 = true) :
    approved c bs e = true ∧ log c = s.log ∧
    let t := (propose a s c bs e).1
    t.log = s.log ++ [e.p.event] ∧ t.snapshot = after s.snapshot e.p.event ∧
    t.balance + e.p.gross = s.balance ∧ t.writes + 1 = s.writes ∧
    ScopeOK a e.p.event := by
  by_cases pre : approved c bs e = true
  · rw [propose,ite_eq_left pre] at yes ⊢
    by_cases fit : s.log.length + [e.p.event].length ≤ limit
    · rw [Matched.equivalent fit] at yes ⊢
      obtain ⟨rev,append,_,state,cost,count,scope,_⟩ := committed yes
      rw [run_cons,run_nil] at state
      exact ⟨pre,rev,append,state,by simpa [debit,Payment.event] using cost,
        count,scope _ (by simp)⟩
    · rw [Matched.append,ite_eq_right (fun h => fit h.1)] at yes
      contradiction
  · simp [propose,pre] at yes

theorem bound_commit (ok : c.checked = true) (base : transfers c.pre = [])
    (yes : (propose a s c bs e).2 = true) :
    bs = wire c ∧ verdict c.final e = 0 ∧ s.snapshot = c.final.book ∧
    (step s.snapshot e.p.event).2 = e.row ∧
    (propose a s c bs e).1.snapshot = (record c.final e).book := by
  obtain ⟨pre,rev,_,state,_⟩ := accepted yes
  obtain ⟨_,same,v⟩ := (local_check ok base).mp pre
  have link : s.snapshot = c.final.book := by
    rw [Store.snapshot,← rev,captured ok]
    exact congrArg Prod.fst (RewardFlow.projected ..)
  rw [state,link,(admission v).1]
  exact ⟨same,v,rfl,(admission v).2.2,rfl⟩

theorem paid (ok : c.checked = true) (base : transfers c.pre = [])
    (yes : (propose a s c bs e).2 = true) :
    let t := (propose a s c bs e).1.snapshot
    e.p.key ∉ c.final.keys ∧ e.p.recipient = e.q.author ∧
    e.p.recipient = e.q.reader ∧ e.p.payer ≠ e.p.recipient ∧ e.q.reviewer ≠ e.q.author ∧
    (t.balance e.p.payer).total + e.p.gross = (s.snapshot.balance e.p.payer).total ∧
    (t.balance e.p.recipient).total = (s.snapshot.balance e.p.recipient).total + e.p.net ∧
    t.fees.total = s.snapshot.fees.total + e.p.charge ∧ e.p.charge = fee e.p.gross ∧
    e.p.charge + e.p.net = e.p.gross ∧ ∀ k, assets t k = assets s.snapshot k := by
  obtain ⟨_,v,link,_,post⟩ := bound_commit ok base yes
  obtain ⟨⟨_,_,new⟩,⟨_,_,_,review⟩,_,_,author,reader,different,_⟩ := authorized v
  obtain ⟨debit,credit,cost,charge,total⟩ := amounts v
  rw [post,link]
  exact ⟨new,author,reader,different,review,debit,credit,cost,charge,total,conserved _ _⟩

theorem after_commit (yes : (propose a s c bs e).2 = true)
    (later : Authority) (budget writes : Nat) (extra : List Event) (data : Bytes) (retry : Evidence) :
    let t := (propose a s c bs e).1
    let next : Store := ⟨t.log ++ extra,budget,writes⟩
    propose later next c data retry = (next,false) := by
  obtain ⟨_,rev,append,_⟩ := accepted yes
  apply stale
  intro same
  have lengths := congrArg List.length same
  simp [rev,append] at lengths

end RewardRevision
