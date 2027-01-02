namespace Succession

def readPrefix (pin : String) :=
  ["wtn-asset", "pq-succession", pin, "first", "read"]

def resume (pin : String) (reported : Option (List String)) :=
  if reported = none ∨ reported = some (readPrefix pin) then some (readPrefix pin) else none

theorem same_mandate {pin : String} {report : Option (List String)} {argv : List String}
    (ok : resume pin report = some argv) :
    argv = readPrefix pin ∧ (report = none ∨ report = some argv) := by
  unfold resume at ok
  split at ok
  · cases ok
    exact ⟨rfl, by assumption⟩
  · contradiction

theorem wrong_pin {a b : String} (different : a ≠ b) :
    resume a (some (readPrefix b)) = none := by
  simp [resume, readPrefix, Ne.symm different]

theorem lost_ack (pin : String) : resume pin none = some (readPrefix pin) := by
  simp [resume]

theorem no_init (pin : String) (report : Option (List String)) :
    resume pin report ≠ some ["wtn-asset", "pq-succession", pin, "first", "init"] := by
  intro h
  have := (same_mandate h).1
  simp [readPrefix] at this

end Succession
