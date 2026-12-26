import Repairs

namespace Refine

def Acceptable (p : Zyme.Packet) (h xs : Tests) :=
  (certify p h = true ∧ xs.length ≤ 1024) ∧ review (stage p h) xs = .pass xs.length

theorem checked_iff {c : Saved} {p : Zyme.Packet} {h xs : Tests} :
    (commitChecked c p h xs).serial ≠ c.serial ↔ Acceptable p h xs := by
  constructor
  · intro yes
    have post := committed yes
    have pass := post.2.2.2.2.2.1
    rw [(same_report post.2.2.1 xs).2] at pass
    unfold commitChecked at yes
    split at yes
    · exact ⟨by assumption,pass⟩
    · contradiction
  · rintro ⟨good,pass⟩
    simp [commitChecked,good.1,good.2,pass,push]

def admit (c : Saved) (h xs : Tests) (b : Nat) (rs : List Repair)
    (terminal : Option (Zyme.Packet × Nat)) : Saved :=
  match terminal, rebuild xs rs h b with
  | some (p,n),some (j,left) =>
    if b ≤ 100000 ∧ 0 < n ∧ n ≤ left then commitChecked c p j xs else c
  | _,_ => c

theorem no_finalist (c : Saved) (h xs : Tests) (b : Nat) (rs : List Repair) :
    admit c h xs b rs none = c := by simp [admit]

theorem admit_iff {c : Saved} {h xs : Tests} {b : Nat} {rs : List Repair}
    {terminal : Option (Zyme.Packet × Nat)} :
    (admit c h xs b rs terminal).serial ≠ c.serial ↔
      ∃ p n j left, terminal = some (p,n) ∧ rebuild xs rs h b = some (j,left) ∧
        (b ≤ 100000 ∧ 0 < n ∧ n ≤ left) ∧ Acceptable p j xs := by
  constructor
  · intro issued
    unfold admit at issued
    split at issued
    · rename_i p n j left good
      split at issued
      · exact ⟨p,n,j,left,rfl,good,by assumption,checked_iff.mp issued⟩
      · contradiction
    · contradiction
  · rintro ⟨p,n,j,left,rfl,rebuilt,enough,ok⟩
    simp only [admit,rebuilt,ite_eq_left enough]
    exact checked_iff.mpr ok

theorem unchanged {c : Saved} {h xs : Tests} {b : Nat} {rs : List Repair}
    {terminal : Option (Zyme.Packet × Nat)}
    (same : (admit c h xs b rs terminal).serial = c.serial) :
    admit c h xs b rs terminal = c := by
  unfold admit at *
  split <;> simp_all only
  split <;> simp_all only
  exact unissued same

theorem final_rejected {c : Saved} {h xs : Tests} {b : Nat} {rs : List Repair}
    {q : Zyme.Packet} {n : Nat} (bad : ¬Agrees (model q (Zyme.invoke q)) xs) :
    admit c h xs b rs (some (q,n)) = c := by
  apply unchanged
  apply Decidable.byContradiction
  intro yes
  obtain ⟨p,k,j,_,eq,_,_,ok⟩ := admit_iff.mp yes
  cases eq
  have post := committed (c := c) (checked_iff.mpr ok)
  exact bad (check_pass.mp post.2.2.2.2.2.1).2.2.1

structure Issued (c out : Saved) (h xs : Tests) (b : Nat) (rs : List Repair)
    (p : Zyme.Packet) (n : Nat) (j : Tests) : Prop where
  single : out = push c (p,j)
  found : lookup out (c.serial+1) = some (p,j)
  budget : 0 < n ∧ spent rs + n ≤ b ∧ b ≤ 100000
  repairs : rs.length ≤ 14 ∧ h.length + rs.length = j.length
  chain : Steps (stage (initialPacket rs p) h) (List.replicate rs.length xs) (stage p j)
  progress : (missing xs j).length + rs.length ≤ (missing xs h).length
  packet : Verified p j
  size : 0 < xs.length ∧ xs.length ≤ 1024
  source : Agrees (model p (job p)) (j ++ xs)
  code : Agrees (model p (Zyme.invoke p)) (j ++ xs)
  seed : ∀ x ∈ h, answer (Zyme.invoke p (inputs x.args)) = some x.expected ∧
    answer (job (initialPacket rs p) (inputs x.args)) = answer (Zyme.invoke p (inputs x.args))

theorem admitted {c : Saved} {h xs : Tests} {b : Nat} {rs : List Repair}
    {terminal : Option (Zyme.Packet × Nat)}
    (issued : (admit c h xs b rs terminal).serial ≠ c.serial) :
    ∃ p n j, terminal = some (p,n) ∧ Issued c (admit c h xs b rs terminal) h xs b rs p n j := by
  obtain ⟨p,n,j,left,rfl,steps,good,ok⟩ := admit_iff.mp issued
  have accept : (commitChecked c p j xs).serial ≠ c.serial := checked_iff.mpr ok
  obtain ⟨_,found,valid,pos,max,code,source⟩ := committed accept
  obtain ⟨a,d⟩ := agrees_all valid
  obtain ⟨cost,_,length⟩ := accounting steps
  obtain ⟨bound,progress,preserved⟩ := replay_preserves steps valid
  have published : admit c h xs b rs (some (p,n)) = commitChecked c p j xs := by
    simp only [admit,steps,ite_eq_left good]
  refine ⟨p,n,j,rfl,?_⟩
  rw [published]
  refine ⟨?_,found,⟨good.2.1,by have := good.2.2; omega,good.1⟩,⟨bound,length⟩,
    (replay_verified steps valid).2,progress,valid,⟨pos,max⟩,?_,?_,preserved⟩
  · rw [commitChecked,ite_eq_left ok.1,ok.2]
  · exact agrees_append.mpr ⟨a.2.2.2.2,(check_pass.mp source).2.2.1⟩
  · exact agrees_append.mpr ⟨d.2.2.2.2,(check_pass.mp code).2.2.1⟩

theorem confirmed {c : Saved} {h xs j : Tests} {b left n : Nat} {rs : List Repair}
    {p : Zyme.Packet} (steps : rebuild xs rs h b = some (j,left))
    (budget : b ≤ 100000 ∧ 0 < n ∧ n ≤ left) (ok : Acceptable p j xs) :
    Issued c (admit c h xs b rs (some (p,n))) h xs b rs p n j := by
  have yes : (admit c h xs b rs (some (p,n))).serial ≠ c.serial :=
    admit_iff.mpr ⟨p,n,j,left,rfl,steps,budget,ok⟩
  obtain ⟨q,k,last,eq,post⟩ := admitted yes
  cases eq
  have inserted : admit c h xs b rs (some (p,n)) = push c (p,j) := by
    simp only [admit,steps,ite_eq_left budget,commitChecked,ite_eq_left ok.1,ok.2]
  have found := post.found
  rw [inserted,current] at found
  cases found
  exact post

theorem skipped {c : Saved} {p : Zyme.Packet} {h xs : Tests} {i : Nat}
    {seen : Option Answer} {next : Option Tests}
    (miss : review (stage p h) xs = .miss i seen next) : commitChecked c p h xs = c := by
  unfold commitChecked
  split
  · rw [miss]
  · rfl

end Refine
