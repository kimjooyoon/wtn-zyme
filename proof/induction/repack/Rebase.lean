import Pattern
import Selection

namespace Repack

abbrev Mark := Nat × Nat × Nat

structure Reply where
  data : Bytes := []
  offsets : List Mark := []
  deriving DecidableEq

def Reply.join (x y : Reply) : Reply :=
  ⟨x.data ++ y.data,x.offsets ++ y.offsets⟩

def Reply.shift (x : Reply) (nodes start : Nat) : Reply :=
  ⟨x.data, x.offsets.map (fun (i,p,w) => (i+nodes,p+start,w))⟩

def flat (node start : Nat) : List Bytes → Reply
  | [] => {}
  | row :: rest =>
    let r := flat (node+1) (start+row.length) rest
    ⟨row ++ r.data,(node,start,row.length) :: r.offsets⟩

def rebase (unit : Reply) (stride k : Nat) : Nat → Reply
  | 0 => {}
  | n+1 => (unit.shift (k*stride) (k*unit.data.length)).join
      (rebase unit stride (k+1) n)

def repeatTail (front : Reply) (base : Nat) (rows : List Bytes) (n : Nat) : Reply :=
  let unit := flat base front.data.length rows
  (front.join unit).join (rebase unit rows.length 1 n)

def expanded (front : Reply) (base : Nat) (rows : List Bytes) (n : Nat) : Reply :=
  front.join (flat base front.data.length (Pattern.copies rows (n+1)))

theorem join_assoc (x y z : Reply) : (x.join y).join z = x.join (y.join z) := by
  simp [Reply.join,List.append_assoc]

theorem bytes (node start : Nat) (rows : List Bytes) :
    (flat node start rows).data = rows.flatten ∧
    (flat node start rows).offsets.length = rows.length := by
  induction rows generalizing node start with
  | nil => simp [flat]
  | cons row rest ih =>
    obtain ⟨a,b⟩ := ih (node+1) (start+row.length)
    simp [flat,a,b]

theorem concatenate (node start : Nat) (xs ys : List Bytes) :
    flat node start (xs ++ ys) = (flat node start xs).join
      (flat (node+xs.length) (start+xs.flatten.length) ys) := by
  induction xs generalizing node start with
  | nil => simp [flat,Reply.join]
  | cons row rest ih =>
    rw [List.cons_append,flat,ih]
    have a : node + 1 + rest.length = node + (row :: rest).length := by
      rw [List.length_cons]; omega
    have b : start + row.length + rest.flatten.length = start + (row :: rest).flatten.length := by
      rw [List.flatten_cons,List.length_append]; omega
    rw [a,b]
    simp only [flat,Reply.join,List.append_assoc,List.cons_append]

theorem shift (node start dn db : Nat) (rows : List Bytes) :
    (flat node start rows).shift dn db = flat (node+dn) (start+db) rows := by
  induction rows generalizing node start with
  | nil => rfl
  | cons row rest ih =>
    rw [flat, flat, Nat.add_right_comm node dn 1, Nat.add_right_comm start db row.length,
      ← ih (node+1) (start+row.length)]
    rfl

theorem rebased (node start k n : Nat) (rows : List Bytes) :
    rebase (flat node start rows) rows.length k n =
      flat (node+k*rows.length) (start+k*rows.flatten.length) (Pattern.copies rows n) := by
  induction n generalizing k with
  | zero => rfl
  | succ n ih =>
    rw [rebase,ih,(bytes node start rows).1,shift,Pattern.copies,concatenate]
    simp only [Nat.succ_mul,Nat.add_assoc]

theorem exactReply (front : Reply) (base : Nat) (unit : List Bytes) (n : Nat) :
    repeatTail front base unit n = expanded front base unit n := by
  rw [repeatTail,expanded,join_assoc,rebased,Pattern.copies,concatenate]
  simp only [Nat.one_mul]

theorem observer {β : Type} (read : Reply → β) (front : Reply) (base : Nat)
    (unit : List Bytes) (n g cost : Nat) :
    read (if shorter g cost then repeatTail front base unit n else expanded front base unit n) =
    read (expanded front base unit n) := by
  rw [exactReply,ite_self]

end Repack

run_cmd Rewards.audit [``Repack.join_assoc,``Repack.bytes,``Repack.concatenate,
  ``Repack.shift,``Repack.rebased,``Repack.exactReply,``Repack.observer]
