import Identification

namespace Identification

open Refine (Example Tests Agrees Advance)
open AffineDAG (Form)

def Excluded (h : Tests) := ¬∃ f, Agrees (predictor f) h

variable {a b : Refine.Stage} {c d : Candidate} {xs h k : Tests} {f : Form}

theorem new_input (step : Advance a xs b) :
    ∃ x ∈ xs, b.history = a.history ++ [x] ∧ ∀ y ∈ a.history, y.args ≠ x.args := by
  obtain ⟨_,x,_,_,eq,_,bad,_,saved,correct,old⟩ := Refine.corrected step
  refine ⟨x,by simp [eq],saved,?_⟩
  intro y hy same
  have prior := (step.before.2.2.2.2 y hy).2.2
  have after := (old y hy).2.2
  rw [same,correct.2.2] at after
  rw [same,← Option.some.inj after] at prior
  exact bad.2.2.2 (bad.2.2.1.symm.trans prior)

theorem richer (step : Advance a xs b) : Diverse b.history := by
  obtain ⟨x,_,saved,fresh⟩ := new_input step
  have nonempty : a.history ≠ [] := by
    have lo := step.before.1
    intro none
    rw [none] at lo
    contradiction
  obtain ⟨y,hy⟩ := List.exists_mem_of_ne_nil _ nonempty
  rw [saved,diverse_iff]
  exact ⟨y,List.mem_append_left _ hy,x,by simp,fresh y hy⟩

theorem diverse_append (rich : Diverse h) (tail : Tests) : Diverse (h ++ tail) := by
  obtain ⟨x,hx,y,hy,ne⟩ := diverse_iff.mp rich
  exact diverse_iff.mpr ⟨x,List.mem_append_left _ hx,y,List.mem_append_left _ hy,ne⟩

theorem exclude_append (no : Excluded h) (tail : Tests) : Excluded (h ++ tail) := by
  rintro ⟨f,ok⟩
  exact no ⟨f,(Refine.agrees_append.mp ok).1⟩

theorem refuted {i : Nat} {got : Option Refine.Answer}
    (model : Represents c f) (rich : Diverse c.history)
    (miss : Refine.review c.stage xs = .miss i got (some h)) :
    Excluded h ∧ Diverse h ∧ solve h = none := by
  obtain ⟨_,_,x,_,_,_,_,bad,kept⟩ := Refine.first.mp miss
  have saved : h = c.history ++ [x] := (Refine.saved_iff.mp kept).2.2
  have more : Diverse h := saved ▸ diverse_append rich [x]
  have excluded : Excluded h := by
    rintro ⟨g,fit⟩
    rw [saved,Refine.agrees_append] at fit
    have same := (determined rich (recorded model) fit.1).2.1
    have eq := model.model.trans same
    have now := (fit.2 x (by simp)).2.2
    rw [← eq] at now
    exact bad.2.2.2 (bad.2.2.1.symm.trans now)
  exact ⟨excluded,more,(impossible more).mpr excluded⟩

theorem excludes (pos : c.positive = true) (rich : Diverse c.history)
    (step : Advance c.stage xs b) : Excluded b.history := by
  obtain ⟨_,model⟩ := represent pos
  obtain ⟨_,_,bad⟩ := step.feedback
  exact (refuted model rich bad).1

theorem permanent {rounds : List Tests} (pos : c.positive = true) (rich : Diverse c.history)
    (step : Advance c.stage xs a) (later : Refine.Steps a rounds b) :
    Excluded b.history ∧ solve b.history = none := by
  obtain ⟨_,_,added,saved,_⟩ := Refine.extended later
  rw [saved]
  have blocked := exclude_append (excludes pos rich step) added
  exact ⟨blocked,(impossible (diverse_append (richer step) added)).mpr blocked⟩

theorem ineligible (no : Excluded c.history) : c.positive = false := by
  cases yes : c.positive with
  | false => rfl
  | true =>
    obtain ⟨f,model⟩ := represent yes
    exact False.elim (no ⟨f,recorded model⟩)

inductive Path : Candidate → List Candidate → Prop
  | stop (c : Candidate) : Path c []
  | more {c d : Candidate} {xs : Tests} {tail : List Candidate}
      (step : Advance c.stage xs d.stage) (later : Path d tail) : Path c (d::tail)

variable {tail : List Candidate}

theorem none_left (path : Path c tail) (no : Excluded c.history) :
    (c::tail).countP Candidate.positive = 0 := by
  induction path with
  | stop => simp [ineligible no]
  | @more c d xs tail step later ih =>
    obtain ⟨x,_,saved,_⟩ := new_input step
    have next : Excluded d.history := by
      change Excluded d.stage.history
      rw [saved]
      exact exclude_append no [x]
    rw [List.countP_cons,ih next,ineligible no]
    rfl

theorem at_most_one (path : Path c tail) (rich : Diverse c.history) :
    (c::tail).countP Candidate.positive ≤ 1 := by
  induction path with
  | stop =>
    rw [List.countP_cons,List.countP_nil]
    split <;> decide
  | @more c d xs tail step later ih =>
    rw [List.countP_cons]
    split
    · rename_i pos
      rw [none_left later (excludes pos rich step)]
      decide
    · exact ih (richer step)

theorem at_most_two (path : Path c tail) :
    (c::tail).countP Candidate.positive ≤ 2 := by
  cases path with
  | stop =>
    rw [List.countP_cons,List.countP_nil]
    split <;> decide
  | more step rest =>
    have bound := at_most_one rest (richer step)
    rw [List.countP_cons]
    split <;> omega

theorem second_requires_duplicates (path : Path c tail)
    (two : (c::tail).countP Candidate.positive = 2) :
    c.positive = true ∧ ∀ x ∈ c.history, ∀ y ∈ c.history, x.args = y.args := by
  constructor
  · cases path with
    | stop => simp [List.countP_cons] at two; split at two <;> contradiction
    | more step rest =>
      have bound := at_most_one rest (richer step)
      rw [List.countP_cons] at two
      split at two
      · assumption
      · omega
  · intro x hx y hy
    apply Decidable.byContradiction
    intro diff
    have rich := diverse_iff.mpr ⟨x,hx,y,hy,diff⟩
    have bound := at_most_one path rich
    omega

end Identification
