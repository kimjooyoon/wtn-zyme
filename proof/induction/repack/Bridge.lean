import Layout

namespace Repack.Codec

open Book

def numberFrom (base : Nat) : List Tx → List Entry
  | [] => []
  | x :: xs => (base,x) :: numberFrom (base+1) xs

def repeated (front : List Entry) (base : Nat) (unit : List Tx) (n : Nat) :=
  front ++ numberFrom base (Pattern.copies unit (n+1))

def selected (a : Parties) (front : List Entry) (base : Nat)
    (unit : List Tx) (n g cost : Nat) :=
  choose (emit a 0 front) base (unit.map (line a)) n g cost

theorem sequence (a : Parties) (start base : Nat) (xs : List Tx) :
    emit a start (numberFrom base xs) = flat base start (xs.map (line a)) := by
  induction xs generalizing start base with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.map_cons,numberFrom,emit,flat,ih]

theorem mapCopies {α β : Type} (f : α → β) (xs : List α) (n : Nat) :
    (Pattern.copies xs n).map f = Pattern.copies (xs.map f) n := by
  induction n with
  | zero => rfl
  | succ n ih => rw [Pattern.copies,List.map_append,ih,Pattern.copies]

variable (a : Parties) (front : List Entry) (base : Nat) (unit : List Tx) (n g cost : Nat)

theorem reference :
    emit a 0 (repeated front base unit n) =
      expanded (emit a 0 front) base (unit.map (line a)) n := by
  rw [repeated,append,Nat.zero_add,sequence,mapCopies,expanded]

theorem chosen :
    selected a front base unit n g cost = emit a 0 (repeated front base unit n) := by
  rw [selected,choose,exactReply,ite_self,reference]

theorem decoded :
    read a (nodes (repeated front base unit n)) (selected a front base unit n g cost) =
      some (events a (repeated front base unit n)) :=
  (read_iff _ _ _).mpr (chosen a front base unit n g cost).symm

variable (auth : Authority) (s : Store) (rev : List Event)

theorem submitted :
    deliver (read a (nodes (repeated front base unit n))) auth s rev
      (selected a front base unit n g cost) =
    submit auth s rev (events a (repeated front base unit n)) := by
  rw [deliver,decoded]

theorem bound (xs : List Entry) (r : Reply) :
    let out := deliver (read a (nodes xs)) auth s rev r
    out.2 = true ∧ out.1.log = s.log ++ events a xs ↔
      emit a 0 xs = r ∧ Ready auth s rev (events a xs) := by
  dsimp only
  rw [← read_iff,deliver]
  cases read a (nodes xs) r with
  | none => simp
  | some es =>
    dsimp only
    by_cases ok : Ready auth s rev es
    · simp only [submit,ite_eq_left ok,true_and,List.append_cancel_left_eq,Option.some.injEq]
      exact ⟨fun h => ⟨h,h ▸ ok⟩, And.left⟩
    · simp only [submit,ite_eq_right ok,Bool.false_eq_true,false_and,Option.some.injEq]
      exact iff_of_false id fun ⟨h,yes⟩ => ok (h.symm ▸ yes)

theorem malformed (ids : List Nat) (r : Reply)
    (bad : ∀ xs, nodes xs = ids → emit a 0 xs ≠ r) :
    deliver (read a ids) auth s rev r = (s,false) := by
  rw [deliver]
  cases h : read a ids r with
  | none => rfl
  | some es =>
    obtain ⟨xs,ok,_⟩ := Option.map_eq_some_iff.mp h
    obtain ⟨scan,ns⟩ := Option.filter_eq_some_iff.mp ok
    exact (bad xs (of_decide_eq_true ns) ((inspect_iff _ _ _ _).mp scan)).elim

theorem refuse (bad : failed ∈ (run s.snapshot (events a (repeated front base unit n))).2) :
    let xs := repeated front base unit n
    deliver (read a (nodes xs)) auth s rev (selected a front base unit n g cost) = (s,false) ∧
    ∃ pre post, (run s.snapshot (events a xs)).2 = pre ++ failed :: post ∧ failed ∉ pre ∧
      settle s.snapshot (events a xs) = (s.snapshot,pre.length+1) := by
  exact rollback ((read_iff _ _ _).mpr (reference a front base unit n)) bad g cost

theorem once (ok : (deliver (read a (nodes (repeated front base unit n))) auth s rev
    (selected a front base unit n g cost)).2 = true) :
    let xs := repeated front base unit n
    let t := (deliver (read a (nodes xs)) auth s rev (selected a front base unit n g cost)).1
    rev = s.log ∧ t.log = s.log ++ events a xs ∧ settle s.snapshot (events a xs) = (t.snapshot,0) ∧
    (∀ k, assets t.snapshot k = assets s.snapshot k +
      incoming k (events a xs) (run s.snapshot (events a xs)).2) ∧
    (∀ other b next, deliver other b t rev next = (t,false)) := by
  have evidence := commitOnce ((read_iff _ _ _).mpr (reference a front base unit n)) g cost ok
  refine ⟨evidence.1,evidence.2.1,evidence.2.2.1,evidence.2.2.2.1,?_⟩
  intro other b next
  rw [submitted] at ok ⊢
  rw [deliver]
  cases other next with
  | none => rfl
  | some es => exact revision_once ok b es

end Repack.Codec

run_cmd Rewards.audit [``Repack.Codec.sequence,``Repack.Codec.mapCopies,
  ``Repack.Codec.reference,``Repack.Codec.chosen,``Repack.Codec.decoded,
  ``Repack.Codec.submitted,``Repack.Codec.bound,``Repack.Codec.malformed,
  ``Repack.Codec.refuse,``Repack.Codec.once]
