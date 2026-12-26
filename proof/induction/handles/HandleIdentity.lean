import HandleProjection

namespace Handles

def entries (s : Store α) := s.queue false ++ s.queue true

def Unique (s : Store α) := ∀ a ∈ entries s, ∀ b ∈ entries s, a.1 = b.1 → a = b

theorem old_or_new {s : Store α} {x : Insert α} {q : Bool} {e : Entry α}
    (ok : Valid s) (mem : e ∈ (remember s x).queue q) :
    e = (s.serial+1,x.2) ∨ e ∈ s.queue q := by
  simp only [remember] at mem
  split at mem
  · have rev := List.mem_reverse.mpr mem
    rw [newest (ok.2 q).1 (positive q)] at rev
    exact (List.mem_cons.mp (List.mem_of_mem_take rev)).imp_right List.mem_reverse.mp
  · exact .inr mem

theorem subset_insert {s : Store α} {x : Insert α} {e : Entry α}
    (ok : Valid s) (mem : e ∈ entries (remember s x)) :
    e = (s.serial+1,x.2) ∨ e ∈ entries s := by
  rcases List.mem_append.mp mem with h | h
  · exact (old_or_new ok h).imp_right fun a => List.mem_append.mpr (.inl a)
  · exact (old_or_new ok h).imp_right fun a => List.mem_append.mpr (.inr a)

theorem key_bound {s : Store α} {e : Entry α} (ok : Valid s)
    (mem : e ∈ entries s) : e.1 ≤ s.serial := by
  rcases List.mem_append.mp mem with h | h
  · exact ((ok.2 false).2 e h).2
  · exact ((ok.2 true).2 e h).2

theorem unique_insert {s : Store α} (ok : Valid s) (u : Unique s) (x : Insert α) :
    Unique (remember s x) := by
  intro a ha b hb eq
  rcases subset_insert ok ha with rfl | left <;> rcases subset_insert ok hb with rfl | right
  · rfl
  · have := key_bound ok right
    simp only at eq
    omega
  · have := key_bound ok left
    simp only at eq
    omega
  · exact u a left b right eq

theorem unique_step {s : Store α} (ok : Valid s) (u : Unique s) (cmd : Change α) :
    Unique (step s cmd) := by
  cases cmd with
  | none => exact u
  | some x =>
    rw [step]
    split
    · exact unique_insert ok u x
    · exact u

theorem unique_run {s : Store α} (ok : Valid s) (u : Unique s) (ops : List (Change α)) :
    Unique (run s ops) := by
  induction ops generalizing s with
  | nil => exact u
  | cons x xs ih => exact ih (step_valid ok x) (unique_step ok u x)

theorem found_iff {s : Store α} (u : Unique s) (k : Nat) (a : α) :
    record s k = some (k,a) ↔ (k,a) ∈ entries s := by
  constructor
  · intro yes
    obtain ⟨_,pre,post,h,_⟩ := List.find?_eq_some_iff_append.mp yes
    simp [entries,h]
  · intro h
    have any : (record s k).isSome = true := List.find?_isSome.mpr ⟨(k,a),h,by simp [matchesId]⟩
    obtain ⟨e,hits⟩ := Option.isSome_iff_exists.mp any
    obtain ⟨equal,pre,post,split,_⟩ := List.find?_eq_some_iff_append.mp hits
    have mem : e ∈ entries s := by simp [entries,split]
    rw [hits,u e mem (k,a) h (by simpa [matchesId] using equal)]

end Handles
