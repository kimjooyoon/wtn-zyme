import Index
import Pages

namespace Book.Sparse

abbrev Mask := Nat → Bool

def rank (m : Mask) : Nat → Nat
  | 0 => 0
  | j + 1 => rank m j + if m j then 1 else 0

def mark (m : Mask) (i j : Nat) : Bool := if j = i then true else m j

theorem ordered (m : Mask) {i j : Nat} (le : i ≤ j) : rank m i ≤ rank m j := by
  induction j with
  | zero => simp [show i = 0 by omega]
  | succ j ih =>
    by_cases e : i = j+1
    · simp [e]
    rw [rank]
    have := ih (by omega)
    omega

theorem strict (m : Mask) {i j : Nat} (lt : i < j) (hit : m i) :
    rank m i < rank m j := by
  have h := ordered m (i := i+1) (j := j) lt
  rw [rank, ite_eq_left hit] at h
  omega

theorem shifted (m : Mask) {i : Nat} (miss : m i = false) (j : Nat) :
    rank (mark m i) j = if i < j then rank m j + 1 else rank m j := by
  induction j with
  | zero => simp [rank]
  | succ j ih =>
    simp only [rank, ih, mark]
    by_cases eq : j = i
    · subst j
      simp [miss]
    simp only [ite_eq_right eq]
    repeat' split
    all_goals omega

structure Small where
  mask : Mask
  slot : Nat → Nat

def Small.read (s : Small) (i : Nat) : Coins :=
  if s.mask i then Index.decode (s.slot (rank s.mask i)) else {}

def Small.write (s : Small) (i w : Nat) : Small :=
  let k := rank s.mask i
  ⟨mark s.mask i, fun j =>
    if j = k then w else if s.mask i || decide (j < k) then s.slot j else s.slot (j-1)⟩

theorem replace (s : Small) {i : Nat} (hit : s.mask i) (w j : Nat) :
    (s.write i w).read j = if j = i then Index.decode w else s.read j := by
  have id : mark s.mask i = s.mask := by
    funext t
    unfold mark
    split
    · subst t; exact hit.symm
    · rfl
  simp only [Small.write, Small.read, id, hit, Bool.true_or, ite_true]
  by_cases same : j = i
  · subst j; simp [hit]
  rw [ite_eq_right same]
  by_cases hj : s.mask j
  · have ne : rank s.mask j ≠ rank s.mask i := by
      rcases Nat.lt_or_gt_of_ne same with h|h
      · exact Nat.ne_of_lt (strict _ h hj)
      · exact Nat.ne_of_gt (strict _ h hit)
    rw [ite_eq_right ne]
  · simp [hj]

theorem insert (s : Small) {i : Nat} (miss : s.mask i = false) (w j : Nat) :
    (s.write i w).read j = if j = i then Index.decode w else s.read j := by
  simp only [Small.write, Small.read, shifted _ miss, miss, Bool.false_or,
    decide_eq_true_eq, mark]
  by_cases same : j = i
  · subst j; simp
  rw [ite_eq_right same, ite_eq_right same]
  by_cases hj : s.mask j
  · rw [ite_eq_left hj, ite_eq_left hj]
    rcases Nat.lt_or_gt_of_ne same with h|h
    · have lt := strict _ h hj
      rw [ite_eq_right (by omega : ¬i < j), ite_eq_right (by omega), ite_eq_left lt]
    · have le := ordered s.mask (Nat.le_of_lt h)
      rw [ite_eq_left h, ite_eq_right (by omega), ite_eq_right (by omega), Nat.add_sub_cancel]
  · simp [hj]

theorem read_write (s : Small) {p : Coins} {w : Nat} (enc : Index.encode p = some w)
    (i j : Nat) : (s.write i w).read j = if j = i then p else s.read j := by
  cases test : s.mask i with
  | false => rw [insert s test, (Index.lossless enc).2]
  | true => rw [replace s test, (Index.lossless enc).2]

theorem fits_seven (s : Small) {i : Nat} (k : i < 64) (limit : rank s.mask 64 ≤ 7)
    (room : s.mask i ∨ rank s.mask 64 < 7) (w : Nat) :
    rank s.mask i < 7 ∧ rank (s.write i w).mask 64 ≤ 7 := by
  simp only [Small.write]
  cases test : s.mask i with
  | false =>
    have := ordered s.mask (Nat.le_of_lt k)
    rw [shifted _ test, ite_eq_left k]
    simp [test] at room
    omega
  | true =>
    have := strict _ k test
    have id : mark s.mask i = s.mask := by
      funext t
      unfold mark
      split
      · subst t; exact test.symm
      · rfl
    rw [id]; omega

def unpack (s : Small) (j : Nat) := if s.mask j then s.slot (rank s.mask j) else 0

theorem unpack_read (s : Small) (j : Nat) : Index.decode (unpack s j) = s.read j := by
  unfold unpack Small.read
  split <;> rfl

theorem packed (s : Small) {p : Coins} {w : Nat} (ok : Index.encode p = some w) (i j : Nat) :
    Index.decode (if j = i then w else unpack s j) = if j = i then p else s.read j := by
  split
  · exact (Index.lossless ok).2
  · exact unpack_read s j

theorem fits_decoded (w : Nat) : Storage.fits Storage.cells16 (Index.decode w) := by
  unfold Storage.fits Storage.cells16 Index.decode
  split <;> simp only <;> omega

def cells (words : Nat → Nat) (j : Fin 64) : Storage.Cell Storage.cells16 :=
  Storage.cell _ _ (fits_decoded (words j.val))

theorem widen (words : Nat → Nat) (i j : Fin 64) (p : Coins) (ok : Storage.fits Storage.cells64 p) :
    Storage.read (Storage.promote (cells words) i p ok j) =
    if i = j then p else Index.decode (words j.val) := by
  rw [Storage.read_promote]
  rfl

theorem widen_small (s : Small) (i j : Fin 64) (p : Coins) (ok : Storage.fits Storage.cells64 p) :
    Storage.read (Storage.promote (cells (unpack s)) i p ok j) =
    if i = j then p else s.read j.val := by
  rw [widen, unpack_read]

def group (x : UInt16) := x.toNat / 64
def lane (x : UInt16) := x.toNat % 64

theorem bounds (x : UInt16) : group x < 1024 ∧ lane x < 64 := by
  have := UInt16.toNat_lt x
  unfold group lane
  omega

theorem split_key {x y : UInt16} : group x = group y ∧ lane x = lane y ↔ x = y := by
  rw [← UInt16.toNat_inj]
  unfold group lane
  omega

abbrev Table := Nat → Nat → Coins

def get (d : Table) (x : UInt16) := d (group x) (lane x)
def set (d : Table) (x : UInt16) (p : Coins) : Table :=
  fun g j => if g = group x ∧ j = lane x then p else d g j

theorem set_read (d : Table) (x y : UInt16) (p : Coins) :
    get (set d x p) y = if y = x then p else get d y := by
  simp only [get, set, split_key]

def bucket (d : Table) (i : Nat) (page : Nat → Coins) : Table :=
  fun g => if g = i then page else d g

theorem single_bucket (d : Table) (x : UInt16) (p : Coins) (page : Nat → Coins)
    (same : ∀ j, page j = if j = lane x then p else d (group x) j) :
    bucket d (group x) page = set d x p := by
  funext g j
  unfold bucket set
  by_cases eg : g = group x
  · subst g; simp [same]
  · simp [eg]

def table (src : UInt16 → Coins) : Table :=
  fun g j => src (UInt16.ofNat (g * 64 + j))

theorem layout (src : UInt16 → Coins) (x : UInt16) : get (table src) x = src x := by
  simp only [get, table, group, lane]
  rw [Nat.mul_comm, Nat.div_add_mod, UInt16.ofNat_toNat]

structure Cache where
  cold : Table
  hot : UInt16
  warm : UInt16
  first : Coins
  second : Coins

def Cache.read (c : Cache) (x : UInt16) :=
  if x = c.hot then c.first else if x = c.warm then c.second else get c.cold x

def Cache.put (c : Cache) (x : UInt16) (p : Coins) : Cache :=
  if x = c.hot then {c with first := p}
  else if x = c.warm then {c with second := p}
  else ⟨set c.cold c.warm c.second, x, c.hot, p, c.first⟩

theorem distinct (c : Cache) (h : c.hot ≠ c.warm) (x : UInt16) (p : Coins) :
    (c.put x p).hot ≠ (c.put x p).warm := by
  unfold Cache.put
  split
  · exact h
  split
  · exact h
  · assumption

theorem coherent (c : Cache) (x y : UInt16) (p : Coins) :
    (c.put x p).read y = if y = x then p else c.read y := by
  unfold Cache.put
  split
  · simp_all [Cache.read]
  split
  · simp only [Cache.read]; grind
  · simp only [Cache.read, set_read]

def replay (xs : List (UInt16 × Coins)) (f : UInt16 → Coins) : UInt16 → Coins :=
  xs.foldl (fun d r x => if x = r.1 then r.2 else d x) f

theorem trace (xs : List (UInt16 × Coins)) (c : Cache) :
    (xs.foldl (fun b r => b.put r.1 r.2) c).read = replay xs c.read := by
  induction xs generalizing c with
  | nil => rfl
  | cons r xs ih =>
    rw [List.foldl_cons, ih, show (c.put r.1 r.2).read =
       (fun y => if y = r.1 then r.2 else c.read y) from funext (fun y => coherent c r.1 y r.2)]
    rfl

def handoff (a : Index.Address) (s : Index.Values) (n : Nat) (k : UInt16) (p : Coins) : Cache :=
  ⟨table (fun y => if y = k then {} else Index.expand a (s.read (n+1)) n y),
   k, a.key n, p, s.tail (n % 2)⟩

theorem spill {a : Index.Address} {n : Nat} (ok : a.valid (n+1))
    (s : Index.Values) (k y : UInt16) (p : Coins) :
    (handoff a s n k p).read y = if y = k then p else Index.read a s (n+1) y := by
  simp only [handoff, Cache.read, layout]
  by_cases hk : y = k
  · simp [hk]
  rw [ite_eq_right hk, ite_eq_right hk, ite_eq_right hk]
  by_cases eq : y = a.key n
  · rw [eq, ite_eq_left rfl, Index.recent ok]
  have h := Index.expanded ok (s.read (n+1)) y
  simp only [Index.expand, ite_eq_right eq] at h
  rw [ite_eq_right eq, h]
  rfl

end Book.Sparse
