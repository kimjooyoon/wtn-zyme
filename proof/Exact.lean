import Closure

namespace Zyme.Exact

def scan (test : Nat → Bool) : Nat → Bool
  | 0 => true
  | n + 1 => test n && scan test n

theorem scan_iff (test : Nat → Bool) (n : Nat) :
    scan test n = true ↔ ∀ i < n, test i = true := by
  induction n with
  | zero => simp [scan]
  | succ n ih =>
    rw [scan, Bool.and_eq_true, ih]
    constructor
    · rintro ⟨last, prev⟩ i hi
      by_cases eq : i = n
      · subst i; exact last
      · exact prev i (by omega)
    · intro h
      exact ⟨h n (by omega), fun i hi => h i (by omega)⟩

def words (test : UInt64 → Bool) : Bool :=
  scan (fun n => test (UInt64.ofNat n)) (2^64)

theorem words_iff (test : UInt64 → Bool) :
    words test = true ↔ ∀ w, test w = true := by
  unfold words
  rw [scan_iff]
  constructor
  · intro h w
    simpa only [UInt64.ofNat_toNat] using h w.toNat w.toNat_lt
  · exact fun h i _ => h (UInt64.ofNat i)

def set (base : Inputs) (i : UInt8) (w : UInt64) : Inputs :=
  fun k => if k = i then w else base k

def cover (test : Inputs → Bool) : List UInt8 → Inputs → Bool
  | [], base => test base
  | i :: rest, base => words (fun w => cover test rest (set base i w))

theorem cover_iff (test : Inputs → Bool) (slots : List UInt8) (base : Inputs) :
    cover test slots base = true ↔
    ∀ x : Inputs, (∀ k, k ∉ slots → x k = base k) → test x = true := by
  induction slots generalizing base with
  | nil =>
    constructor
    · intro h x hx
      have he : x = base := funext (fun k => hx k (by simp))
      subst x; exact h
    · exact fun h => h base (fun _ _ => rfl)
  | cons i rest ih =>
    rw [cover, words_iff]
    constructor
    · intro h x hx
      apply (ih _).mp (h (x i)) x
      intro k hk
      by_cases he : k = i
      · simp [set, he]
      · simp only [set, he, ↓reduceIte]
        exact hx k (by simp [he,hk])
    · intro h w
      apply (ih _).mpr
      intro x hx
      apply h x
      intro k hk
      simp only [List.mem_cons, not_or] at hk
      simpa [set, hk.1] using hx k hk.2

def slots := (List.range (2^8)).map UInt8.ofNat

theorem every (k : UInt8) : k ∈ slots :=
  List.mem_map.mpr ⟨k.toNat, List.mem_range.mpr k.toNat_lt, UInt8.ofNat_toNat⟩

def equivalent (p q : Packet) : Bool :=
  cover (fun x => decide (meaning p x = meaning q x)) slots (fun _ => 0)

theorem exact_iff (p q : Packet) :
    equivalent p q = true ↔ ∀ x, meaning p x = meaning q x := by
  unfold equivalent
  rw [cover_iff]
  constructor
  · exact fun h x => of_decide_eq_true (h x (fun k hk => (hk (every k)).elim))
  · exact fun h x _ => decide_eq_true (h x)

theorem operational (p q : Packet) (hp : check p = some ()) (hq : check q = some ()) :
    equivalent p q = true ↔ invoke p = invoke q := by
  rw [exact_iff, implementation (check_sound _ hp), implementation (check_sound _ hq)]
  exact ⟨funext, fun h x => congrFun h x⟩

end Zyme.Exact
