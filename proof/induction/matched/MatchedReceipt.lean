import MatchedDecision

namespace MatchedBridge

open Book
open Book.Matched (projected cached fields restore)

abbrev Fields := Nat × Option Nat

def output (s : Store) (ids : List Nat) :=
  ids.map (fun i => fields (s.snapshot.balance i))

def Readback (s : Store) (ids : List Nat) (rows : List Fields) :=
  rows.map restore = ids.map s.snapshot.balance ∧
  ∀ keep, cached (fun i => fields ((projected s).balance i)) keep (fun _ => none) ids = rows

structure Committed (a : Authority) (s : Store) (rev es : List Event) (t : Store) : Prop where
  fresh : rev = s.log
  log : t.log = s.log ++ es
  changed : t.log ≠ rev
  replay : t.snapshot = (run s.snapshot es).1
  debit : t.balance + Book.debit es = s.balance
  count : t.writes + es.length = s.writes
  scope : ∀ e ∈ es, ScopeOK a e
  clean : failed ∉ (run s.snapshot es).2
  conservation : ∀ k, assets t.snapshot k =
    assets s.snapshot k + incoming k es (run s.snapshot es).2
  stale : ∀ other more, Book.Matched.append other t rev more = (t,false)

variable {s : Store} {rev es : List Event} {a : Authority} {f : Fault} {ids : List Nat}
  {rows : List Fields}

theorem readback (measured : output s ids = rows) : Readback s ids rows := by
  subst rows
  constructor
  · simp [output,Function.comp_def,Book.Matched.lossless]
  · exact Book.Matched.snapshot s ids

theorem committed (ok : refusal a s rev es = none) :
    Committed a s rev es (Book.Matched.append a s rev es).1 := by
  have pass : (Book.Matched.append a s rev es).2 = true := by rw [decision,ok]; rfl
  have same := Book.Matched.equivalent (a := a) (rev := rev) (no_refusal.mp ok).1
  have stale : ∀ other more, Book.Matched.append other (Book.Matched.append a s rev es).1
      rev more = ((Book.Matched.append a s rev es).1,false) :=
    fun other more => (Book.Matched.once pass other more).2.2.2
  rw [same] at pass stale ⊢
  obtain ⟨fresh,log,changed,replay,debit,count,scope,clean⟩ := Book.committed pass
  exact ⟨fresh,log,changed,replay,debit,count,scope,clean,committed_assets pass,stale⟩

theorem rollback (bad : refusal a s rev es = some f) :
    let t := (Book.Matched.append a s rev es).1
    t = s ∧ ∀ ids, output t ids = output s ids := by
  rw [rejected bad]
  exact ⟨rfl,fun _ => rfl⟩

theorem precedence :
    let a : Authority := ⟨fun _ => true,20⟩
    let s : Store := ⟨[⟨2,0,0,19⟩],20,2⟩
    let es : List Event := [⟨4,0,0,20⟩,⟨2,0,0,1⟩]
    let rich := { s with balance := 21 }
    position s es = some 0 ∧ refusal a s [] es = some (18,1) ∧
      refusal a rich [] es = some (19,0) ∧ refusal a rich s.log es = some (7,0) := by
  decide +kernel

end MatchedBridge
