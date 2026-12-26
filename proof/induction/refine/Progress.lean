import Review

namespace Refine

structure Stage where
  model : Model
  history : Tests

def Ready (s : Stage) := Trained s.model s.history

structure Advance (a : Stage) (xs : Tests) (b : Stage) : Prop where
  before : Ready a
  after : Ready b
  feedback : ∃ i got, check a.model a.history xs = .miss i got (some b.history)

theorem fresh {m : Model} {history : Tests} {x : Example} {got : Option Answer}
    (trained : Trained m history) (bad : Counter m x got) : x ∉ history := by
  intro mem
  exact bad.2.2.2 (bad.2.2.1.symm.trans (trained.2.2.2.2 x mem).2.2)

theorem saved_iff {h next : Tests} {x : Example} :
    some next = retain h x ↔ 0 < h.length ∧ h.length < 16 ∧ next = h ++ [x] := by
  unfold retain
  split <;> simp_all <;> omega

theorem cap {m : Model} {h xs : Tests} {i : Nat} {got : Option Answer} {saved : Option Tests}
    (miss : check m h xs = .miss i got saved) :
    saved = none ↔ h.length = 0 ∨ 16 ≤ h.length := by
  obtain ⟨_,_,_,_,_,_,_,_,rfl⟩ := first.mp miss
  unfold retain
  split <;> simp only [reduceCtorEq,false_iff,true_iff] <;> omega

theorem corrected {a b : Stage} {xs : Tests} (step : Advance a xs b) :
    ∃ front x tail got, xs = front ++ x :: tail ∧ Agrees a.model front ∧
      Counter a.model x got ∧ x ∉ a.history ∧ b.history = a.history ++ [x] ∧
      Fits b.model x ∧ Agrees b.model a.history := by
  obtain ⟨_,got,bad⟩ := step.feedback
  obtain ⟨_,front,x,tail,eq,old,_,counter,saved⟩ := first.mp bad
  have next := (saved_iff.mp saved).2.2
  have trained := step.after.2.2.2.2
  rw [next,agrees_append] at trained
  exact ⟨front,x,tail,got,eq,old,counter,fresh step.before counter,next,
    trained.2 x (by simp),trained.1⟩

theorem changed {a b : Stage} {xs : Tests} (step : Advance a xs b) :
    a.model.ty = b.model.ty ∧ a.model.arity = b.model.arity ∧ a.model.eval ≠ b.model.eval := by
  obtain ⟨_,x,_,_,_,_,bad,_,_,good,_⟩ := corrected step
  refine ⟨bad.1.symm.trans good.1,bad.2.1.symm.trans good.2.1,?_⟩
  intro same
  exact bad.2.2.2 (bad.2.2.1.symm.trans ((congrFun same x.args).trans good.2.2))

theorem conflicting {x y : Example} {h : Tests} (mem : x ∈ h)
    (input : x.args = y.args) (diff : x.expected ≠ y.expected) :
    ¬∃ m, Trained m (h ++ [y]) := by
  rintro ⟨m,t⟩
  have both := agrees_append.mp t.2.2.2.2
  have left := (both.1 x mem).2.2
  have right := (both.2 y (by simp)).2.2
  rw [input,right] at left
  exact diff (Option.some.inj left.symm)

inductive Steps : Stage → List Tests → Stage → Prop
  | stop {a} (ok : Ready a) : Steps a [] a
  | more {a b c xs rounds} (step : Advance a xs b) (tail : Steps b rounds c) :
      Steps a (xs::rounds) c

theorem extended {a b : Stage} {rounds : List Tests} (path : Steps a rounds b) :
    Ready a ∧ Ready b ∧ ∃ added, b.history = a.history ++ added ∧ added.length = rounds.length := by
  induction path with
  | stop ok => exact ⟨ok,ok,[],by simp,rfl⟩
  | more step _ ih =>
    obtain ⟨_,last,added,eq,len⟩ := ih
    obtain ⟨_,x,_,_,_,_,_,_,next,_,_⟩ := corrected step
    exact ⟨step.before,last,x::added,by simp [eq,next],by simp [len]⟩

theorem bounded {a b : Stage} {rounds : List Tests} (path : Steps a rounds b) :
    a.history.length + rounds.length = b.history.length ∧ rounds.length ≤ 14 := by
  obtain ⟨firstOk,lastOk,added,eq,len⟩ := extended path
  have lo := firstOk.1
  have hi := lastOk.2.1
  rw [eq,List.length_append,len] at hi ⊢
  omega

theorem preserved {a b : Stage} {rounds : List Tests} (path : Steps a rounds b) :
    Agrees b.model a.history ∧
      ∀ x ∈ a.history, b.model.eval x.args = a.model.eval x.args := by
  obtain ⟨start,finish,added,eq,_⟩ := extended path
  have all := finish.2.2.2.2
  rw [eq,agrees_append] at all
  exact ⟨all.1,fun x mem => (all.1 x mem).2.2.trans (start.2.2.2.2 x mem).2.2.symm⟩

theorem permanent {a b c : Stage} {rounds : List Tests} {xs : Tests}
    (step : Advance a xs b) (path : Steps b rounds c) :
    ∃ x ∈ xs, ¬Fits a.model x ∧ Fits c.model x := by
  obtain ⟨_,x,_,_,eq,_,bad,_,next,_,_⟩ := corrected step
  refine ⟨x,by simp [eq],fun yes => bad.2.2.2 (bad.2.2.1.symm.trans yes.2.2),?_⟩
  exact (preserved path).1 x (by simp [next])

def missing (xs h : Tests) := xs.filter fun x => decide (x ∉ h)

theorem decreases {a b : Stage} {xs : Tests} (step : Advance a xs b) :
    (missing xs b.history).length < (missing xs a.history).length := by
  obtain ⟨_,x,_,_,eq,_,_,new,next,_,_⟩ := corrected step
  have mem : x ∈ missing xs a.history := by simp [missing,eq,new]
  have reduce : missing xs b.history =
      (missing xs a.history).filter fun y => decide (y ≠ x) := by
    simp [missing,next,List.filter_filter,ne_eq,Bool.and_comm]
  rw [reduce]
  apply Nat.lt_of_le_of_ne (List.length_filter_le _ _)
  intro same
  simpa using List.length_filter_eq_length_iff.mp same x mem

theorem fixed {a b : Stage} {xs : Tests} {n : Nat} (path : Steps a (List.replicate n xs) b) :
    (missing xs b.history).length + n ≤ (missing xs a.history).length := by
  induction n generalizing a with
  | zero => cases path; simp
  | succ n ih =>
    rw [List.replicate_succ] at path
    cases path with
    | more step tail =>
      have smaller := decreases step
      have rest := ih tail
      omega

theorem complete {a b : Stage} {xs : Tests} {n : Nat} (path : Steps a (List.replicate n xs) b)
    (pos : 0 < xs.length) (bound : xs.length ≤ 4096)
    (enough : (missing xs a.history).length ≤ n) :
    check b.model b.history xs = .pass xs.length := by
  have decrease := fixed path
  have covered : missing xs b.history = [] := List.length_eq_zero_iff.mp (by omega)
  have kept := (extended path).2.1.2.2.2.2
  apply check_pass.mpr
  refine ⟨pos,bound,fun x mem => kept x ?_,rfl⟩
  simpa using List.filter_eq_nil_iff.mp covered x mem

end Refine
