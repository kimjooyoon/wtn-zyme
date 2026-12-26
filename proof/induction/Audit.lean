import Witness
import Compiler
import Incremental

namespace Adaptive

open Book

structure Cache where
  db : State := {}
  gross : Nat := 0
  escrowed : Nat := 0

def cacheEngine (shrink : Bool) : Engine Cache := fun d e =>
  let g := addIssued d.gross d.db e
  let h := updateHeld d.escrowed d.db e
  let t := if shrink then retire (after d.db e) e.arg else after d.db e
  (⟨t,g,h⟩,cached t (allowed d.db e) g h)

def Coherent (s : State) (d : Cache) :=
  Aligned s d.db ∧ d.gross = total s ∧ d.escrowed = held s

theorem empty_cache : Coherent {} {} := by
  refine ⟨⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩,?_,?_⟩
  · rw [total,assets_empty,assets_empty]
  · rw [held,escrow_blank (s:={}) rfl,escrow_blank (s:={}) rfl]

theorem cache_sim (shrink : Bool) :
    Simulates Coherent (fun _ => True) audited (cacheEngine shrink) := by
  intro s d e rel _
  obtain ⟨aligned,cg,ch⟩ := rel
  have next : Aligned (after s e) (after d.db e) := by
    simp only [after,step,aligned.accepts]
    split
    · exact aligned.commit _
    · exact aligned
  have db : Aligned (after s e) (if shrink then retire (after d.db e) e.arg else after d.db e) := by
    split
    · exact next.retire _
    · exact next
  have g : addIssued d.gross d.db e = total (after s e) := by
    rw [← total_increment,cg]
    simp only [addIssued,aligned.accepts]
  have h : updateHeld d.escrowed d.db e = held (after s e) := by
    rw [← held_increment,ch]
    simp only [updateHeld,aligned.accepts,aligned.reward]
  refine ⟨⟨db,g,h⟩,?_⟩
  simp only [audited,cacheEngine,← cached_audit,g,h,cached,aligned.accepts,db.fees,db.paid]

variable {U I : Type}

theorem cache_adaptive (shrink : Bool) (p : Program U I)
    {s : State} {d : Cache} (rel : Coherent s d) (c : Control U) (xs : List I) :
    Equivalent Coherent (execute audited p s c xs) (execute (cacheEngine shrink) p d c xs) :=
  simulation (cache_sim shrink) p s d c xs rel (by simp)

theorem cache_observed (shrink : Bool) (p : Policy U I)
    {s : State} {d : Cache} (rel : Coherent s d) (c : Control U) (xs : List I) :
    observe (drive audited p s c xs) = observe (drive (cacheEngine shrink) p d c xs) :=
  observed (cache_sim shrink) (by unfold Restricted; intros; trivial) rel _ _

def CachedSnapshot (q : Zyme.Packet) (mask : Nat) (seed : Row) (xs : List Row)
    (r : Answer) : Prop :=
  Snapshot q mask seed xs r audited audited ∧
  ∀ shrink, outcome (cacheEngine shrink) {} (Zyme.invoke q) mask seed xs = r

theorem mixed_case (q : Zyme.Packet) (mask : Nat) (seed : Row) (xs : List Row)
    (r : Answer) (h : Zyme.check q = some ())
    (sample : outcome (cacheEngine false) {} (Zyme.meaning q) mask seed xs = r) :
    CachedSnapshot q mask seed xs r := by
  have cert := Zyme.check_sound q h
  have eq : outcome audited {} (Zyme.meaning q) mask seed xs = r :=
    (cache_observed false _ empty_cache _ _).trans sample
  unfold CachedSnapshot Snapshot
  rw [job_meaning cert, Zyme.implementation cert]
  exact ⟨⟨eq,eq,eq⟩,fun shrink => (cache_observed shrink _ empty_cache _ _).symm.trans eq⟩

theorem audit_rollback {s : State} {e : Event} (bad : allowed s e = false)
    (c : Control U) (u : U) :
    (audited s e).1 = s ∧ c.receive u (audited s e).2 =
      ⟨c.user,cached s false (total s) (held s),c.index + 1⟩ := by
  have same := failure_atomic ((failed_iff s e).mpr bad)
  refine ⟨same,?_⟩
  simp only [audited,same,bad,← cached_audit]
  rfl

theorem audit_keep (s : State) (e : Event) (idx : Nat) :
    Entry.keep ⟨idx,e,(audited s e).2⟩ = Entry.keep ⟨idx,e,(step s e).2⟩ := by
  cases h : allowed s e
  · simp [Entry.keep,audited,auditRow,h,(failed_iff s e).mpr h,failed,List.replicate_succ]
  · simp [Entry.keep,audited,auditRow,h,(accepted h).2,success]

theorem audit_replay (p : Program U I) (s : State) (c : Control U) (xs : List I) :
    let t := execute audited p s c xs
    let es := writes t.log
    (run s es).1 = t.ledger ∧ failed ∉ (run s es).2 ∧ auditing s es = written t.log := by
  induction xs generalizing s c with
  | nil => simp [execute,writes,written,events,receipts,auditing,run_nil]
  | cons i xs ih =>
    simp only [execute]
    split
    · exact ih _ _
    · rename_i e u _
      have tail := ih (after s e) (c.receive u (audited s e).2)
      simp only [writes,written,events,receipts] at tail ⊢
      cases keep : Entry.keep ⟨c.index,e,(step s e).2⟩ with
      | false =>
        have same := discarded keep
        rw [same] at tail
        simp only [List.filter_cons,audit_keep,keep,Bool.false_eq_true,ite_false]
        simpa only [audited,same] using tail
      | true =>
        have ok : (step s e).2 ≠ failed := by
          intro h
          simp [Entry.keep,h,failed,List.replicate_succ] at keep
        simp only [List.filter_cons,audit_keep,keep,ite_true,List.map_cons,run_cons,
          auditing,List.mem_cons,Ne.symm ok,false_or]
        exact ⟨tail.1,tail.2.1,congrArg (List.cons _) tail.2.2⟩

theorem cache_replay {shrink : Bool} {p : Policy U I} {s : State} {d : Cache}
    {c : Control U} {xs : List I} {t : Result Cache U} (rel : Coherent s d)
    (ok : drive (cacheEngine shrink) p d c xs = .inr t) :
    let es := writes t.log
    Coherent (run s es).1 t.ledger ∧ failed ∉ (run s es).2 ∧ auditing s es = written t.log := by
  obtain ⟨db,_,log⟩ := cache_adaptive shrink (eraseFault p) rel c xs
  obtain ⟨state,cleanRun,rows⟩ := audit_replay (eraseFault p) s c xs
  dsimp only
  rw [← complete ok,← log,state]
  exact ⟨db,cleanRun,rows⟩

def Cache.Valid (d : Cache) :=
  d.gross < UInt64.size ∧ d.db.withdrawn + d.db.fees.total + d.escrowed ≤ d.gross ∧
  (∀ i, i < limit → (d.db.claim i).reward.total ≤ d.escrowed) ∧
  ∀ ok, let r := cached d.db ok d.gross d.escrowed
        r.length = 8 ∧ ∀ n ∈ r, n < UInt64.size

theorem cache_valid {s : State} {d : Cache} (rel : Coherent s d)
    (ht : total s < UInt64.size) : d.Valid := by
  obtain ⟨db,g,h⟩ := rel
  have bal : d.db.withdrawn + d.db.fees.total + d.escrowed ≤ d.gross := by
    rw [g,h,← db.paid,← db.fees]
    simp [total,assets,Coins.part,Coins.total,held]
    omega
  rw [← g] at ht
  refine ⟨ht,bal,?_,?_⟩
  · intro i hi
    rw [← db.reward,h]
    have less (k : Kind) : (s.claim i).reward.part k ≤ escrow s k :=
      sum_bound (fun j => (s.claim j).reward.part k) hi
    exact Nat.add_le_add (less .free) (less .earned)
  · intro ok
    refine ⟨rfl,?_⟩
    intro n hn
    cases ok <;> simp [cached] at hn <;> unfold UInt64.size at * <;> omega

theorem cache_bounded {shrink : Bool} {p : Policy U I} {c : Control U} {xs : List I}
    {t : Result Cache U} (ok : drive (cacheEngine shrink) p {} c xs = .inr t)
    (len : xs.length ≤ limit) : t.ledger.Valid := by
  have size : (writes t.log).length ≤ limit := by
    rw [← complete ok]
    unfold writes events
    rw [List.length_map]
    exact Nat.le_trans (List.length_filter_le _ _) (Nat.le_trans (counts _ _ _ _ _).2 len)
  apply cache_valid (cache_replay empty_cache ok).1
  rw [total, empty_conservation, empty_conservation]
  exact (audit _ size).1

namespace Witness

def forgetFailure : Engine Cache := fun d e =>
  let (t,r) := cacheEngine true d e
  (t, if r.head? = some 0 then List.replicate 8 0 else r)

theorem audit_feedback :
    let inputs := [[1,2,1,0,10,0],[1,4,1,0,11,0],[0,4,1,0,0,1],[1,2,1,0,1,1]]
    let actual := execute (cacheEngine true) policy {} seed inputs
    let erased := execute forgetFailure policy {} seed inputs
    actual.control.user = 2 ∧ actual.control.user = erased.control.user ∧
    actual.ledger.gross = 21 ∧ erased.ledger.gross = 11 := by decide +kernel

end Witness

end Adaptive
