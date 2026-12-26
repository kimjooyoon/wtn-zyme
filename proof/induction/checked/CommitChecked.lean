import Window

namespace Refine

abbrev Saved := Cache (Zyme.Packet × Tests)

def commitChecked (c : Saved) (p : Zyme.Packet) (h xs : Tests) : Saved :=
  if certify p h = true ∧ xs.length ≤ 1024 then
    match review (stage p h) xs with
    | .pass _ => push c (p,h)
    | _ => c
  else c

theorem committed {c : Saved} {p : Zyme.Packet} {h xs : Tests}
    (issued : (commitChecked c p h xs).serial ≠ c.serial) :
    (commitChecked c p h xs).serial = c.serial + 1 ∧
    lookup (commitChecked c p h xs) (c.serial+1) = some (p,h) ∧
    Verified p h ∧ 0 < xs.length ∧ xs.length ≤ 1024 ∧
    check (model p (Zyme.invoke p)) h xs = .pass xs.length ∧
    check (model p (job p)) h xs = .pass xs.length := by
  unfold commitChecked at *
  split at issued
  · rename_i ok
    rw [ite_eq_left ok]
    cases r : review (stage p h) xs <;> rw [r] at issued <;> try exact (issued rfl).elim
    have v := verified ok.1
    obtain ⟨pos,_,_,len⟩ := check_pass.mp r
    exact ⟨rfl,current c (p,h),v,pos,ok.2,
      (same_report v xs).2.trans (r.trans (congrArg Report.pass len)),
      (same_report v xs).1.trans (r.trans (congrArg Report.pass len))⟩
  · exact (issued rfl).elim

theorem unissued {c : Saved} {p : Zyme.Packet} {h xs : Tests}
    (same : (commitChecked c p h xs).serial = c.serial) :
    commitChecked c p h xs = c := by
  unfold commitChecked at *
  split at same
  · rename_i ok
    rw [ite_eq_left ok]
    cases r : review (stage p h) xs <;> rw [r] at same <;> first | rfl | simp [push] at same
  · rename_i no
    exact ite_eq_right no

run_cmd inspectProofs [``committed, ``unissued]

end Refine
