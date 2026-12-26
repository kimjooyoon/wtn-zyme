import MatchedAudit

namespace Contention

structure Window where
  start : Nat
  finish : Nat

inductive Timed : Nat → List Window → Prop where
  | done : Timed lo []
  | push (mono : lo ≤ t) (invoked : w.start ≤ t) (openAt : t < w.finish)
      (tail : Timed t ws) : Timed lo (w::ws)

def arrange (lo : Nat) : List Window → Bool
  | [] => true
  | w::ws =>
    let t := max lo w.start
    decide (t < w.finish) && arrange t ws

variable {lo tick : Nat} {w z : Window} {ws xs ys zs : List Window}

theorem earlier (ok : Timed lo ws) (before : tick ≤ lo) : Timed tick ws := by
  cases ok with
  | done => exact .done
  | push mono start close tail => exact .push (Nat.le_trans before mono) start close tail

theorem feasible : arrange lo ws = true ↔ Timed lo ws := by
  induction ws generalizing lo with
  | nil => exact iff_of_true rfl .done
  | cons w ws ih =>
    rw [arrange,Bool.and_eq_true,decide_eq_true_eq,ih]
    constructor
    · rintro ⟨h,next⟩
      exact .push (Nat.le_max_left _ _) (Nat.le_max_right _ _) h next
    · intro ok
      cases ok with
      | push mono start close tail =>
        have first := Nat.max_le.mpr ⟨mono,start⟩
        exact ⟨Nat.lt_of_le_of_lt first close,earlier tail first⟩

theorem drop_calls (ok : Timed lo (xs ++ ys)) : Timed lo ys := by
  induction xs generalizing lo with
  | nil => exact ok
  | cons w xs ih =>
    cases ok with
    | push mono _ _ tail => exact earlier (ih tail) mono

theorem ordered (ok : Timed lo (xs ++ w :: (ys ++ z :: zs))) :
    w.start < z.finish := by
  have fromW := drop_calls ok
  cases fromW with
  | push _ start _ tail =>
    cases drop_calls tail with
    | push mono _ close _ => exact Nat.lt_of_le_of_lt (Nat.le_trans start mono) close

theorem no_reversal (done : z.finish ≤ w.start) :
    arrange lo (xs ++ w :: (ys ++ z :: zs)) = false := by
  apply Bool.eq_false_iff.mpr
  intro yes
  exact Nat.not_lt.mpr done (ordered (feasible.mp yes))

end Contention
