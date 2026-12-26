import Wire

namespace Zyme

def digits : Nat → Nat → List Nat
  | 0, _ => []
  | k + 1, n => n % 256 :: digits k (n / 256)

theorem digits_correct (k n : Nat) (h : n < 256 ^ k) : little (digits k n) = n := by
  induction k generalizing n with
  | zero => simp at h; subst n; rfl
  | succ k ih =>
    change n % 256 + 256 * little (digits k (n / 256)) = n
    rw [ih _ (by rw [Nat.div_lt_iff_lt_mul (by decide), ← Nat.pow_succ]; exact h),
      Nat.mod_add_div]

def encode : Inst → List Nat
  | .lit x =>
    if x < 128 then [128 + x.toNat] else
      1 :: digits 8 x.toNat
  | .slot i => [10, i.toNat]
  | .pick 0 => [4]
  | .pick d => [11, d % 256, d / 256]
  | .drop => [6]
  | .bin op => [opCode op]
  | .emit .num => [48]
  | .emit .bit => [54]

theorem unpack_one (i : Inst) (tail : List Nat) :
    unpack (encode i ++ tail) = (unpack tail).bind (fun r => some (i :: r)) := by
  cases i with
  | lit x =>
    rw [encode]
    split
    · rw [Nat.add_comm]
      simp [unpack, Nat.add_sub_cancel]
    · change (do
        let v ← checked (little (digits 8 x.toNat))
        return Inst.lit v :: (← unpack tail)) = _
      rw [digits_correct _ _ x.toNat_lt_size, checked, dite_eq_left x.toNat_lt_size,
        UInt64.ofNatLT_toNat]
      rfl
  | slot i =>
    change (do
      let v ← byte i.toNat
      return Inst.slot v :: (← unpack tail)) = _
    rw [byte, dite_eq_left i.toNat_lt_size, UInt8.ofNatLT_toNat]
    rfl
  | pick d =>
    cases d with
    | zero => rfl
    | succ d =>
      change (do
        return Inst.pick (little [(d+1) % 256, (d+1) / 256]) :: (← unpack tail)) = _
      simp [little, Nat.mod_add_div]
  | drop => rfl
  | bin op => cases op <;> rfl
  | emit t => cases t <;> rfl

theorem unpack_many (code : List Inst) : unpack (code.flatMap encode) = some code := by
  induction code with
  | nil => rfl
  | cons x xs ih =>
    rw [List.flatMap_cons, unpack_one, ih]
    rfl

abbrev ready (k : Nat) (code : List Inst) : Prop :=
  (code.flatMap encode).length ≤ k ∧ (code.flatMap encode).all (· < 256) = true

theorem ready_append {a b : List Inst} {n m k : Nat} (ha : ready n a) (hb : ready m b)
    (h : n + m ≤ k) : ready k (a ++ b) := by
  simp only [ready, List.flatMap_append, List.length_append, List.all_append, Bool.and_eq_true]
  exact ⟨Nat.le_trans (Nat.add_le_add ha.1 hb.1) h, ha.2, hb.2⟩

theorem ready_pick (d : Nat) (hd : d < 65536) : ready 3 [.pick d] := by
  cases d with
  | zero => decide
  | succ d =>
    simp [ready, encode]
    omega

theorem ready_emit (n : Nat) (x : Node) (h : n ≤ 2048) : ready 9 (emit n x) := by
  have bounded : ∀ i, depth n i ≤ n := by intro i; unfold depth; split <;> omega
  cases x with
  | lit x =>
    simp only [emit, ready, List.flatMap_cons, List.flatMap_nil, List.append_nil, encode]
    split
    · have hx : x.toNat < 128 := UInt64.lt_iff_toNat_lt.mp ‹x < 128›
      simp; omega
    · simp [digits, Nat.mod_lt]
  | slot i => simp [ready, emit, encode]; exact i.toNat_lt
  | bin op a b =>
    have ho : ready 1 [.bin op] := by cases op <;> decide
    have pa := ready_pick (depth n a) (by have := bounded a; omega)
    have pb := ready_pick (depth n b + 1) (by have := bounded b; omega)
    exact ready_append pa (ready_append pb ho (k := 4) (by decide)) (by decide)
  | root ty i =>
    have ho : ready 1 [.emit ty] := by cases ty <;> decide
    exact ready_append (ready_pick (depth n i) (by have := bounded i; omega)) ho (by decide)

theorem ready_drop (n : Nat) : ready n (List.replicate n .drop) := by
  induction n with
  | zero => decide
  | succ n ih =>
    rw [List.replicate_succ]
    exact ready_append (a := [.drop]) (n := 1) (by decide) ih (by omega)

theorem ready_lower (n : Nat) (g : List Node) (h : n + g.length ≤ 2048) :
    ready (10 * g.length + n) (lower n g ++ List.replicate (g.foldl next n) .drop) := by
  induction g generalizing n with
  | nil => simpa [lower] using ready_drop n
  | cons x xs ih =>
    rw [lower, List.append_assoc, List.foldl_cons, List.length_cons]
    rw [List.length_cons] at h
    have hn : next n x ≤ n + 1 := by cases x <;> simp [next]
    exact ready_append (ready_emit n x (by omega)) (ih _ (by omega)) (by omega)

def assemble (g : List Node) := (compile g).flatMap encode

theorem assemble_sound (g : List Node) (h : g.length ≤ 2048) :
    (assemble g).length ≤ 10 * g.length ∧ decode (assemble g) = some (compile g) ∧
    ∀ ρ, evalStack ρ (compile g) = evalDag ρ g := by
  have ok : ready (10 * g.length) (compile g) := ready_lower 0 g (by omega)
  have len : (assemble g).length ≤ 65535 := Nat.le_trans ok.1 (by omega)
  refine ⟨ok.1, ?_, fun ρ => ?_⟩
  · have valid : (assemble g).all (· < 256) = true := ok.2
    simp [decode, guard, len, valid]
    exact unpack_many (compile g)
  · simp [evalStack, compile_correct, evalDag, Function.comp_def]

end Zyme
