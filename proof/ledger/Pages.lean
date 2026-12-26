import Frame

namespace Book.Storage

abbrev cells16 := 65536
abbrev cells32 := 4294967296
abbrev cells64 := 18446744073709551616

def fits (b : Nat) (p : Coins) := p.free < b ∧ p.earned < b
instance (b : Nat) (p : Coins) : Decidable (fits b p) := by unfold fits; infer_instance

def required (p : Coins) :=
  if fits cells16 p then cells16 else if fits cells32 p then cells32 else cells64

def width (b : Nat) (p : Coins) := max b (required p)

theorem required_fit {p : Coins} (h : fits cells64 p) : fits (required p) p := by
  unfold required
  split
  · assumption
  · split <;> assumption

theorem minimal {p : Coins} {b : Nat} (representable : fits b p)
    (legal : b = cells16 ∨ b = cells32 ∨ b = cells64) : required p ≤ b := by
  unfold required
  rcases legal with h | h | h <;> subst b
  · simp [representable]
  · rw [ite_eq_left representable]
    split <;> decide
  · split
    · decide
    · split <;> decide

theorem unchanged {p : Coins} {b : Nat} (h : fits b p)
    (legal : b = cells16 ∨ b = cells32 ∨ b = cells64) : width b p = b :=
  Nat.max_eq_left (minimal h legal)

structure Cell (b : Nat) where
  free : Fin b
  earned : Fin b

def read {b : Nat} (c : Cell b) : Coins := ⟨c.free.val,c.earned.val⟩
def cell (b : Nat) (p : Coins) (h : fits b p) : Cell b :=
  ⟨⟨p.free,h.1⟩,⟨p.earned,h.2⟩⟩

theorem roundtrip {b : Nat} {p : Coins} (h : fits b p) : read (cell b p h) = p := rfl

variable {b n : Nat}

def promote (old : Fin n → Cell b) (i : Fin n) (p : Coins)
    (ok : fits cells64 p) (j : Fin n) : Cell (width b p) :=
  if i = j then
    let h := required_fit ok
    cell _ p ⟨Nat.lt_of_lt_of_le h.1 (Nat.le_max_right _ _),
      Nat.lt_of_lt_of_le h.2 (Nat.le_max_right _ _)⟩
  else
    cell _ (read (old j)) ⟨Nat.lt_of_lt_of_le (old j).free.isLt (Nat.le_max_left _ _),
      Nat.lt_of_lt_of_le (old j).earned.isLt (Nat.le_max_left _ _)⟩

theorem read_promote (old : Fin n → Cell b) (i j : Fin n) (p : Coins) (ok : fits cells64 p) :
    read (promote old i p ok j) = if i = j then p else read (old j) := by
  unfold promote
  split <;> rfl

theorem from_empty (i : Fin n) (p : Coins) (h : fits cells64 p) (j : Fin n) :
    read (promote (fun _ => cell cells16 {} (by decide)) i p h j) =
      if i = j then p else {} := by
  rw [read_promote, roundtrip]

end Book.Storage
