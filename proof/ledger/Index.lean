import Compact

namespace Book.Index

def encode (p : Coins) : Option Nat :=
  if p.free < 32 ∧ p.earned < 1024 then some (p.free * 1024 + p.earned)
  else if p.earned < 32 ∧ p.free < 1024 then some (32768 + p.earned * 1024 + p.free)
  else none

def decode (w : Nat) : Coins :=
  if w < 32768 then ⟨w / 1024, w % 1024⟩ else ⟨w % 1024, w / 1024 % 32⟩

theorem lossless {p : Coins} {w : Nat} (h : encode p = some w) :
    w < 65536 ∧ decode w = p := by
  cases p
  simp only [encode] at h
  unfold decode
  split at h
  · have := Option.some.inj h
    split <;> simp only [Coins.mk.injEq] <;> omega
  split at h
  · have := Option.some.inj h
    split <;> simp only [Coins.mk.injEq] <;> omega
  contradiction

structure Pattern where
  period : Nat
  cell : Nat → Nat

def Pattern.read (d : Pattern) (i : Nat) := d.cell (i % d.period)

def Pattern.seal (d : Pattern) (k w : Nat) : Pattern :=
  if d.period > 0 ∧ d.read k = w then d
  else ⟨k + 1, fun j => if j = k then w else d.read j⟩

theorem sealed_word (d : Pattern) {k i : Nat} (w : Nat) (h : i ≤ k) :
    (d.seal k w).read i = if i = k then w else d.read i := by
  unfold Pattern.seal
  split
  · rename_i hp
    split
    · subst i; exact hp.2
    · rfl
  simp only [Pattern.read, Nat.mod_eq_of_lt (show i < k + 1 by omega)]

structure Values where
  pattern : Pattern
  tail : Nat → Coins

def Values.read (s : Values) (n i : Nat) :=
  if i + 2 ≥ n then s.tail (i % 2) else decode (s.pattern.read i)

def Values.write (s : Values) (i : Nat) (p : Coins) : Values :=
  {s with tail := fun j => if j = i % 2 then p else s.tail j}

def Values.push (s : Values) (n w : Nat) (p : Coins) : Values :=
  {s.write n p with pattern := if 2 ≤ n then s.pattern.seal (n - 2) w else s.pattern}

theorem replace (s : Values) (p : Coins) {n i j : Nat} (active : i < n ∧ n ≤ i + 2)
    (present : j < n) :
    (s.write i p).read n j = if j = i then p else s.read n j := by
  simp only [Values.write, Values.read]
  grind

theorem append (s : Values) (p : Coins) {n w j : Nat} (present : j ≤ n)
    (h : 2 ≤ n → encode (s.tail (n % 2)) = some w) :
    (s.push n w p).read (n+1) j = if j = n then p else s.read n j := by
  simp only [Values.read, Values.push, Values.write]
  split
  · grind
  · have two : 2 ≤ n := by omega
    rw [ite_eq_left two, sealed_word _ _ (by omega)]
    have eq := (lossless (h two)).2
    by_cases endpos : j = n - 2
    · rw [ite_eq_left endpos, eq, ite_eq_right (by omega), ite_eq_left (by omega),
          show j % 2 = n % 2 by omega]
    · rw [ite_eq_right endpos, ite_eq_right (by omega), ite_eq_right (by omega)]

structure Address where
  start : UInt16
  step : UInt16
  factor : UInt16
  shift : Nat

def Address.key (a : Address) (i : Nat) := a.start + a.step * UInt16.ofNat i
def Address.rank (a : Address) (x : UInt16) := ((x - a.start) * a.factor).toNat / 2 ^ a.shift
def Address.valid (a : Address) (n : Nat) := ∀ i, i < n → a.rank (a.key i) = i

theorem first (a : Address) : a.valid 1 := by
  intro i hi
  have : i = 0 := by omega
  simp [this, Address.key, Address.rank]

theorem checked_append {a : Address} {n : Nat} {x : UInt16} (ok : a.valid n)
    (next : a.key n = x) (guarded : a.rank x = n) : a.valid (n + 1) := by
  intro i hi
  by_cases he : i = n
  · rw [he, next, guarded]
  exact ok i (by omega)

theorem unique {a : Address} {n i j : Nat} (ok : a.valid n) (hi : i < n) (hj : j < n)
    (h : a.key i = a.key j) : i = j := by
  rw [← ok i hi, ← ok j hj, h]

def read (a : Address) (s : Values) (n : Nat) (x : UInt16) : Coins :=
  if a.rank x < n ∧ a.key (a.rank x) = x then s.read n (a.rank x) else {}

theorem lookup {a : Address} {n i : Nat} (ok : a.valid n) (s : Values) (hi : i < n) :
    read a s n (a.key i) = s.read n i := by
  simp [read, ok i hi, hi]

theorem predecessor (a : Address) (i : Nat) : a.key (i+1) - a.step = a.key i := by
  simp only [Address.key, UInt16.ofNat_add, UInt16.ofNat_one, UInt16.mul_add,
    UInt16.mul_one, ← UInt16.add_assoc, UInt16.add_sub_cancel]

theorem recent {a : Address} {n : Nat} (ok : a.valid (n+1)) (s : Values) :
    read a s (n+1) (a.key n) = s.tail (n % 2) := by
  rw [lookup ok s (by omega), Values.read, ite_eq_left (by omega)]

theorem previous {a : Address} {n : Nat} (ok : a.valid (n+2)) (s : Values) :
    read a s (n+2) (a.key (n+1) - a.step) = s.tail ((n+2) % 2) := by
  rw [predecessor, lookup ok s (by omega), Values.read, ite_eq_left (by omega),
      Nat.add_mod_right]

theorem update {a : Address} {n i : Nat} (ok : a.valid n) (s : Values)
    (p : Coins) (x : UInt16) (active : i < n ∧ n ≤ i + 2) :
    read a (s.write i p) n x = if x = a.key i then p else read a s n x := by
  split
  · rename_i eq
    rw [eq, lookup ok _ active.1, replace s p active active.1, ite_eq_left rfl]
  · rename_i ne
    unfold read
    split
    · rename_i hit
      have hne : a.rank x ≠ i := fun eq => ne (hit.2.symm.trans (congrArg a.key eq))
      rw [replace s p active hit.1, ite_eq_right hne]
    · rfl

theorem grow {a : Address} {n w : Nat} (s : Values) (p : Coins) (x : UInt16)
    (ok : a.valid (n+1)) (h : 2 ≤ n → encode (s.tail (n % 2)) = some w) :
    read a (s.push n w p) (n+1) x = if x = a.key n then p else read a s n x := by
  split
  · rename_i he
    rw [he, lookup ok _ (by omega), append s p (by omega) h, ite_eq_left rfl]
  · rename_i ne
    unfold read
    split
    · rename_i hit
      have hne : a.rank x ≠ n := by
        intro eq
        exact ne (hit.2.symm.trans (congrArg a.key eq))
      rw [append s p (by omega) h, ite_eq_right hne, ite_eq_left ⟨by omega,hit.2⟩]
    · rename_i miss
      rw [ite_eq_right (fun h => miss ⟨by omega,h.2⟩)]

def expand (a : Address) (v : Nat → Coins) : Nat → UInt16 → Coins
  | 0 => fun _ => {}
  | n + 1 => fun x => if x = a.key n then v n else expand a v n x

theorem expanded {a : Address} {n : Nat} (ok : a.valid n) (v : Nat → Coins) (x : UInt16) :
    expand a v n x = if a.rank x < n ∧ a.key (a.rank x) = x then v (a.rank x) else {} := by
  induction n with
  | zero => simp [expand]
  | succ n ih =>
    simp only [expand]
    split
    · rename_i eq
      subst x
      simp [ok n (by omega)]
    · rename_i ne
      rw [ih (fun i hi => ok i (by omega))]
      split
      · rename_i hit
        rw [ite_eq_left ⟨by omega,hit.2⟩]
      · rename_i miss
        split
        · rename_i hit
          have : a.rank x = n := by
            have : ¬a.rank x < n := fun h => miss ⟨h,hit.2⟩
            omega
          exact (ne (hit.2.symm.trans (congrArg a.key this))).elim
        · rfl

theorem fallback {a : Address} {n : Nat} (ok : a.valid n) (s : Values)
    (p : Coins) (k x : UInt16) :
    (if k = x then p else expand a (s.read n) n x) =
    (if k = x then p else read a s n x) := by
  rw [expanded ok]; rfl

end Book.Index
