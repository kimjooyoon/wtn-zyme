import Decompose
import Selection

namespace Factor

open Repack

variable {α : Type} (encode : α → Bytes)

def chunks (xs : List α) := xs.flatMap (fun node => (44 : UInt8) :: encode node)
def headBytes (xs : List α) : Bytes := [91,50,44,91] ++ (chunks encode xs).drop 1
def source (xs : List α) : Bytes := headBytes encode xs ++ [93,93]
def block (xs : List α) : Bytes := [91] ++ (chunks encode xs).drop 1 ++ [93]
def reopen (xs : Bytes) : Bytes := xs.take (xs.length - 2)
def repeatBytes (xs : Bytes) : Bytes := 44 :: xs.dropLast.drop 1

theorem joinChunks (xs ys : List α) :
    chunks encode (xs ++ ys) = chunks encode xs ++ chunks encode ys := by
  rw [chunks,List.flatMap_append]; rfl

theorem reopenSource (xs : List α) : reopen (source encode xs) = headBytes encode xs := by
  rw [reopen,source,List.length_append,show ([93,93] : Bytes).length = 2 by rfl,
    Nat.add_sub_cancel,List.take_left]

theorem repeatBlock {xs : List α} (h : xs ≠ []) :
    repeatBytes (block encode xs) = chunks encode xs := by
  rw [repeatBytes,block,List.dropLast_concat]
  cases xs with
  | nil => contradiction
  | cons => rfl

theorem headAppend {xs : List α} (h : xs ≠ []) (ys : List α) :
    headBytes encode (xs ++ ys) = headBytes encode xs ++ chunks encode ys := by
  have nonempty : 1 ≤ (chunks encode xs).length := by
    cases xs with
    | nil => contradiction
    | cons => simp [chunks]
  rw [headBytes,joinChunks,List.drop_append_of_le_length nonempty,← List.append_assoc]
  rfl

theorem chunkCopies (xs : List α) (n : Nat) :
    chunks encode (Pattern.copies xs n) = Pattern.copies (chunks encode xs) n := by
  induction n with
  | zero => rfl
  | succ n ih => rw [Pattern.copies,joinChunks,ih,Pattern.copies]

def parts (leaf rows : List α) (n : Nat) : Bytes :=
  (reopen (source encode leaf) ++ Pattern.copies (repeatBytes (block encode rows)) n) ++ [93,93]

theorem splice (head : List α) {rows : List α} (h : rows ≠ []) (n : Nat) :
    parts encode (head ++ rows) rows n =
      source encode (head ++ Pattern.copies rows (n+1)) := by
  have nonempty : head ++ rows ≠ [] := by simp [h]
  rw [parts,reopenSource,repeatBlock encode h,←chunkCopies,←headAppend encode nonempty,
    List.append_assoc head rows (Pattern.copies rows n),source]
  rfl

variable {event : α → Bool} {xs : List α} {c : Cut}

theorem leafTail (good : Fits (word xs.reverse) (runLength event xs) c) :
    (once xs c).drop ((once xs c).length-c.width) = unit xs c := by
  rw [retained good,List.length_append,(size good).1,Nat.add_sub_cancel,List.drop_left]

theorem sourceIdentity (good : Fits (word xs.reverse) (runLength event xs) c) :
    parts encode (once xs c) ((once xs c).drop ((once xs c).length-c.width)) c.more =
      source encode xs := by
  have nonempty : unit xs c ≠ [] :=
    List.length_pos_iff.mp ((size good).1.symm ▸ good.2.2.1.1)
  rw [leafTail good,retained good,splice encode _ nonempty]
  exact congrArg (source encode) (reconstruct good).symm

theorem byteBound (good : Fits (word xs.reverse) (runLength event xs) c) :
    let head := reopen (source encode (once xs c))
    let tail := repeatBytes (block encode (unit xs c))
    head.length + c.more * tail.length + 2 = (source encode xs).length := by
  have same := sourceIdentity encode good
  rw [leafTail good] at same
  have measure := congrArg List.length same
  rw [parts,List.length_append,List.length_append,(Pattern.sizes (fun _ => 0) _ _).1] at measure
  exact measure

end Factor

run_cmd Rewards.audit [``Factor.joinChunks,``Factor.reopenSource,``Factor.repeatBlock,
  ``Factor.headAppend,``Factor.chunkCopies,``Factor.splice,``Factor.leafTail,
  ``Factor.sourceIdentity,``Factor.byteBound]
