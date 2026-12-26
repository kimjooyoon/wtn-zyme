import Decompose
import Rebase

namespace Factor

open Repack

variable {α : Type} (event : α → Bool) (draw : α → Bytes)

def lower (node start : Nat) : List α → Reply
  | [] => {}
  | x :: xs =>
    if event x then
      let row := draw x
      let rest := lower (node+1) (start+row.length) xs
      ⟨row ++ rest.data,(node,start,row.length) :: rest.offsets⟩
    else lower (node+1) start xs

theorem concatenate (node start : Nat) (xs ys : List α) :
    lower event draw node start (xs ++ ys) =
      let r := lower event draw node start xs
      r.join (lower event draw (node+xs.length) (start+r.data.length) ys) := by
  induction xs generalizing node start with
  | nil => simp [lower,Reply.join]
  | cons x xs ih =>
    have len : node+1+xs.length = node+(x::xs).length := by
      rw [List.length_cons]; omega
    by_cases h : event x
    · simp only [List.cons_append,lower,h,ite_true,ih,Reply.join,List.append_assoc,List.cons_append,
        List.length_append,len,Nat.add_assoc start]
    · simp only [List.cons_append,lower,h,Bool.false_eq_true,ite_false,ih,len]

theorem consecutive {xs : List α} (ok : ∀ x ∈ xs, event x = true) (node start : Nat) :
    lower event draw node start xs = flat node start (xs.map draw) := by
  induction xs generalizing node start with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.forall_mem_cons] at ok
    simp only [lower,ok.1,ite_true,ih ok.2,List.map_cons,flat]

theorem copyRows {xs : List α} (ok : ∀ x ∈ xs, event x = true) (n : Nat) :
    ∀ x ∈ Pattern.copies xs n, event x = true := by
  induction n with
  | zero => simp [Pattern.copies]
  | succ n ih =>
    intro x hx
    rw [Pattern.copies,List.mem_append] at hx
    exact hx.elim (ok x) (ih x)

theorem drawn (xs : List α) (n : Nat) :
    (Pattern.copies xs n).map draw = Pattern.copies (xs.map draw) n := by
  induction n with
  | zero => rfl
  | succ n ih => rw [Pattern.copies,List.map_append,ih,Pattern.copies]

theorem repeated (head rows : List α) (n : Nat) (h : ∀ x ∈ rows, event x = true) :
    repeatTail (lower event draw 0 0 head) head.length (rows.map draw) n =
    lower event draw 0 0 (head ++ Pattern.copies rows (n+1)) := by
  rw [exactReply,expanded,concatenate]
  dsimp only
  rw [consecutive event draw (copyRows event h _),drawn]
  simp only [Nat.zero_add]

def recover (leaf : List α) (width more : Nat) : Reply :=
  let atNode := leaf.length - width
  repeatTail (lower event draw 0 0 (leaf.take atNode)) atNode
    ((leaf.drop atNode).map draw) more

theorem replay {xs : List α} {c : Cut}
    (good : Fits (word xs.reverse) (runLength event xs) c) :
    recover event draw (once xs c) c.width c.more = lower event draw 0 0 xs := by
  have len : (once xs c).length - c.width = (front xs c).length := by
    rw [retained good,List.length_append,(size good).1,Nat.add_sub_cancel]
  simp only [recover,len]
  rw [retained good,List.take_left,List.drop_left,repeated event draw _ _ _ (allCommands good)]
  exact congrArg (lower event draw 0 0) (reconstruct good).symm

variable [DecidableEq α]

def discover (xs : List α) :=
  (scan (word xs.reverse) (runLength event xs)).cut

def execute (v2 : Bool) (xs : List α) (graphSize base : Nat) : Reply :=
  let c := discover event xs
  if v2 ∧ c.saved ≠ 0 ∧ shorter graphSize base then
    recover event draw (once xs c) c.width c.more
  else lower event draw 0 0 xs

theorem equivalent (v2 : Bool) (xs : List α) (graphSize base : Nat) :
    execute event draw v2 xs graphSize base = lower event draw 0 0 xs := by
  unfold execute
  dsimp only
  split
  · rename_i h
    exact replay event draw ((found _ _).mp h.2.1)
  · rfl

theorem downstream {β : Type} (read : Reply → β) (v2 : Bool) (xs : List α)
    (graphSize base : Nat) :
    read (execute event draw v2 xs graphSize base) = read (lower event draw 0 0 xs) :=
  congrArg read (equivalent event draw v2 xs graphSize base)

end Factor

run_cmd Rewards.audit [``Factor.concatenate,``Factor.consecutive,``Factor.copyRows,
  ``Factor.drawn,``Factor.repeated,``Factor.replay,``Factor.equivalent,``Factor.downstream]
