import CommitChecked

namespace Refine

structure Repair where
  packet : Zyme.Packet
  attempts : Nat
  position : Nat
  observed : Option Answer

def repair (r : Repair) (h xs : Tests) : Option Tests :=
  if certify r.packet h then
    match review (stage r.packet h) xs with
    | .miss i y saved => if i = r.position ∧ y = r.observed then saved else none
    | _ => none
  else none

theorem repair_iff {r : Repair} {h xs next : Tests} :
    repair r h xs = some next ↔
    certify r.packet h = true ∧
      review (stage r.packet h) xs = .miss r.position r.observed (some next) := by
  unfold repair
  cases ok : certify r.packet h <;> simp
  cases event : review (stage r.packet h) xs <;> simp [and_assoc]

theorem first_appended {r : Repair} {h xs next : Tests} (ok : repair r h xs = some next) :
    ∃ before x after, xs = before ++ x :: after ∧ r.position = before.length ∧
      Agrees (stage r.packet h).model before ∧
      Counter (stage r.packet h).model x r.observed ∧
      x ∉ h ∧ next = h ++ [x] := by
  obtain ⟨cert,miss⟩ := repair_iff.mp ok
  obtain ⟨_,pre,x,post,equal,agree,pos,bad,saved⟩ := first.mp miss
  exact ⟨pre,x,post,equal,pos,agree,bad,fresh (verified cert).ready bad,(saved_iff.mp saved).2.2⟩

def rebuild (xs : Tests) : List Repair → Tests → Nat → Option (Tests × Nat)
  | [],h,b => some (h,b)
  | r::rs,h,b =>
    if 0 < r.attempts ∧ r.attempts ≤ b then
      (repair r h xs).bind fun next => rebuild xs rs next (b - r.attempts)
    else none

theorem rebuild_cons {r : Repair} {rs : List Repair} {xs h last : Tests} {b left : Nat} :
    rebuild xs (r::rs) h b = some (last,left) ↔
      (0 < r.attempts ∧ r.attempts ≤ b) ∧
      ∃ next, repair r h xs = some next ∧ rebuild xs rs next (b-r.attempts) = some (last,left) := by
  rw [rebuild]
  by_cases good : 0 < r.attempts ∧ r.attempts ≤ b
  · rw [ite_eq_left good,and_iff_right good,Option.bind_eq_some_iff]
  · rw [ite_eq_right good]
    exact iff_of_false (by simp) (fun h => good h.1)

def spent (rs : List Repair) := (rs.map Repair.attempts).sum

theorem accounting {rs : List Repair} {xs h last : Tests} {b left : Nat}
    (ok : rebuild xs rs h b = some (last,left)) :
    spent rs + left = b ∧ rs.length ≤ spent rs ∧ h.length + rs.length = last.length := by
  induction rs generalizing h b with
  | nil =>
    cases ok
    simp [spent]
  | cons r rs ih =>
    obtain ⟨⟨lo,hi⟩,next,head,tail⟩ := rebuild_cons.mp ok
    obtain ⟨cost,n,len⟩ := ih tail
    obtain ⟨_,x,_,_,_,_,_,_,eq⟩ := first_appended head
    rw [eq,List.length_append,List.length_singleton] at len
    rw [show spent (r :: rs) = r.attempts + spent rs from rfl,List.length_cons]
    omega

def initialPacket : List Repair → Zyme.Packet → Zyme.Packet
  | [],q => q
  | r::_,_ => r.packet

theorem replay_verified {rs : List Repair} {xs h last : Tests} {b left : Nat} {q : Zyme.Packet}
    (ok : rebuild xs rs h b = some (last,left)) (final : Verified q last) :
    Verified (initialPacket rs q) h ∧
    Steps (stage (initialPacket rs q) h) (List.replicate rs.length xs) (stage q last) := by
  induction rs generalizing h b with
  | nil =>
    cases ok
    exact ⟨final,.stop final.ready⟩
  | cons r rs ih =>
    obtain ⟨_,next,head,tail⟩ := rebuild_cons.mp ok
    obtain ⟨cert,miss⟩ := repair_iff.mp head
    obtain ⟨valid,path⟩ := ih tail
    rw [List.length_cons,List.replicate_succ]
    exact ⟨verified cert,.more (update (verified cert) valid miss) path⟩

theorem replay_preserves {rs : List Repair} {xs h last : Tests} {b left : Nat} {q : Zyme.Packet}
    (ok : rebuild xs rs h b = some (last,left)) (final : Verified q last) :
    rs.length ≤ 14 ∧ (missing xs last).length + rs.length ≤ (missing xs h).length ∧
    ∀ x ∈ h, answer (Zyme.invoke q (inputs x.args)) = some x.expected ∧
      answer (job (initialPacket rs q) (inputs x.args)) = answer (Zyme.invoke q (inputs x.args)) := by
  obtain ⟨seed,path⟩ := replay_verified ok final
  exact ⟨by simpa using (bounded path).2,fixed path,chain_code seed final path⟩

end Refine
