import Rewards

namespace Repack

abbrev Bytes := List UInt8
abbrev cap := 1048576

def header (g : Bytes) : Bytes := [91,53,56,44] ++ g ++ [93]

def direct (pin src args : Bytes) : Bytes :=
  [91,52,54,44,34] ++ pin ++ [34,44] ++ src ++ [44] ++ args ++ [93]

def packed (k g pin : Bytes) : Bytes :=
  [91,53,56,44,34] ++ k ++ [34,44] ++ g ++ [44,91,51,44,34] ++ pin ++ [34,93,93]

theorem sizes (g src args pin k : Bytes) (flat : pin.length = 64) (graph : k.length = 64) :
    (header g).length = g.length + 5 ∧
    (direct pin src args).length = src.length + args.length + 73 ∧
    (packed k g pin).length = g.length + 143 := by
  simp only [header,direct,packed,List.length_append,List.length_cons,List.length_nil]
  omega

def select (overhead g base : Nat) : Option Bool :=
  if g + overhead ≤ cap then
    if g + 5 ≤ cap then some (decide (g + 143 < base)) else none
  else some false

def shorter (g base : Nat) := decide (g + 5 ≤ cap ∧ g + 143 < base)

theorem total (g base : Nat) : select 5 g base = some (shorter g base) := by
  by_cases h : g + 5 ≤ cap <;> simp [select,shorter,h]

theorem exactGap (g base : Nat) :
    select 0 g base = none ↔ 1048572 ≤ g ∧ g ≤ 1048576 := by
  unfold select cap
  split <;> grind

theorem onlyGap (g base : Nat) :
    select 0 g base = select 5 g base ↔ g ≤ 1048571 ∨ 1048576 < g := by
  unfold select cap
  split <;> grind

theorem admitted (g src args pin k : Bytes) (flat : pin.length = 64) (graph : k.length = 64) :
    select 5 g.length (direct pin src args).length = some true ↔
    (header g).length ≤ cap ∧ (packed k g pin).length < (direct pin src args).length := by
  rw [total, (sizes g src args pin k flat graph).1, (sizes g src args pin k flat graph).2.2]
  simp [shorter]

theorem minimal (g base : Nat) :
    let actual := if shorter g base then g + 143 else base
    actual ≤ base ∧ (actual = base ↔ cap < g + 5 ∨ base ≤ g + 143) := by
  simp only [shorter,decide_eq_true_eq]
  split <;> omega

def graphFixed (n : Nat) : Nat :=
  if n ≤ 10 then 112 else if n ≤ 100 then 113 else if n ≤ 1000 then 114 else 115

def trim (n g : Nat) := 1048569 + graphFixed n - g
def lastBytes (n g : Nat) := 65535 - trim n g / 4
def countBytes (n g : Nat) := 3 * 65535 + lastBytes n g
def argsSize (n g : Nat) := 4 * countBytes n g + 9 - trim n g % 4
def baseSize (n g : Nat) := 142 + 10 * n + argsSize n g
def outputSize (n g : Nat) := 28 + 2 * countBytes n g + 4 * n

theorem fixed (n : Nat) : 112 ≤ graphFixed n ∧ graphFixed n ≤ 115 := by
  unfold graphFixed
  split <;> grind

theorem realizable (n g : Nat) (days : 2 ≤ n ∧ n ≤ 4088)
    (band : cap - 6 ≤ g ∧ g ≤ cap + 1) :
    8+n ≤ 4096 ∧ 69 + 10*n ≤ cap ∧
    trim n g % 4 ≤ lastBytes n g ∧ 0 < lastBytes n g ∧ lastBytes n g ≤ 65535 ∧
    graphFixed n + argsSize n g = g ∧ outputSize n g ≤ cap := by
  have bound := fixed n
  unfold cap at band
  unfold argsSize outputSize countBytes lastBytes trim cap
  omega

theorem threshold (n g : Nat) (days : 2 ≤ n ∧ n ≤ 4088)
    (band : cap - 6 ≤ g ∧ g ≤ cap + 1) :
    select 5 g (baseSize n g) = some (decide (g ≤ 1048571 ∧ 12 ≤ n)) := by
  have h := (realizable n g days band).2.2.2.2.2.1
  have bound := fixed n
  rw [total]
  unfold shorter baseSize cap
  by_cases on : g ≤ 1048571 ∧ 12 ≤ n
  · rw [decide_eq_true on,decide_eq_true (by omega)]
  · rw [decide_eq_false on,decide_eq_false (by omega)]

end Repack

run_cmd Rewards.audit [``Repack.sizes,``Repack.total,``Repack.exactGap,``Repack.onlyGap,
  ``Repack.admitted,``Repack.minimal,``Repack.fixed,``Repack.realizable,``Repack.threshold]
