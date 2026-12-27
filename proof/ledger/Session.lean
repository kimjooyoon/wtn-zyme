import Market

namespace ClaimSession
open Claims

inductive Input where
  | page
  | accept (rev : Nat) (rows : List Row)
  | invalid

def decode : List Input → Option (Nat × List Row)
  | [.accept rev rows] => some (rev,rows)
  | .page :: tail => decode tail
  | _ => none

theorem terminal {commands : List Input} {rev : Nat} {rows : List Row}
    (h : decode commands = some (rev,rows)) :
    ∃ n, commands = List.replicate n Input.page ++ [.accept rev rows] := by
  induction commands with
  | nil => simp [decode] at h
  | cons x xs ih =>
    cases x with
    | page =>
      obtain ⟨n,rfl⟩ := ih h
      exact ⟨n+1,by simp [List.replicate_succ]⟩
    | invalid => simp [decode] at h
    | accept r ys =>
      cases xs with
      | nil =>
        simp [decode] at h
        exact ⟨0,by simp [h.1,h.2]⟩
      | cons => simp [decode] at h

def finish (p : Policy) (now : Store) (pin next actor : Nat)
    (rows : List Row) (commands : List Input) (checked : Bool) :=
  if checked ∧ commands.length ≤ 2049 ∧ now.rev = pin then
    direct p now pin next actor (decode commands) rows
  else (now,false)

variable {p : Policy} {now after : Store} {pin next actor : Nat}
    {rows : List Row} {commands : List Input} {checked : Bool}

theorem no_approval (h : decode commands = none) :
    finish p now pin next actor rows commands checked = (now,false) := by
  simp [finish,h,direct]

theorem stale (changed : now.rev ≠ pin ∨ checked = false) :
    finish p now pin next actor rows commands checked = (now,false) := by
  rcases changed with h|h <;> simp [finish,h]

theorem verified (ok : finish p now pin next actor rows commands checked = (after,true)) :
    checked ∧ now.rev = pin ∧ commit p now pin next rows = (after,true) ∧
      ∃ n, n ≤ 2048 ∧ commands = List.replicate n Input.page ++ [.accept pin rows] := by
  unfold finish at ok
  split at ok
  · rename_i h
    obtain ⟨auth,rev,commitOk⟩ := direct_approved ok
    obtain ⟨n,eq⟩ := terminal auth
    have lim := h.2.1
    rw [eq] at lim
    simp at lim
    exact ⟨h.1,rev,commitOk,n,by omega,eq⟩
  · simp at ok

theorem equivalent (rev : now.rev = pin) (who : ∀ x ∈ rows, x.actor = actor)
    (n : Nat) (bounded : n ≤ 2048) :
    finish p now pin next actor rows (List.replicate n Input.page ++ [.accept pin rows]) true =
      commit p now pin next rows := by
  have decodeOk : decode (List.replicate n Input.page ++ [.accept pin rows]) = some (pin,rows) := by
    clear bounded
    induction n with
    | zero => rfl
    | succ n ih => simpa [List.replicate_succ,decode] using ih
  simp [finish,rev,decodeOk,direct_eq who,show n + 1 ≤ 2049 by omega]

theorem once (ok : finish p now pin next actor rows commands checked = (after,true))
    (fresh : next ≠ pin) (more : List Input) (later : Nat) (other : List Row) (b : Bool) :
    finish p after pin later actor other more b = (after,false) := by
  have eq := (committed (verified ok).2.2.1).2.1
  exact stale (Or.inl (by rwa [eq]))

end ClaimSession
