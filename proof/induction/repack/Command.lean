import Settlement

namespace Repack.Codec

open Book

structure Parties where
  fromName : Bytes
  toName : Bytes
  payer : Nat
  recipient : Nat

inductive Tag where
  | grant | deposit | pay | withdraw
  deriving DecidableEq

structure Tx where
  tag : Tag
  amount : UInt64
  deriving DecidableEq

def event (a : Parties) (t : Tx) : Event :=
  let v := t.amount.toNat
  match t.tag with
  | .grant => ⟨3,a.payer,0,v⟩
  | .deposit => ⟨2,a.payer,0,v⟩
  | .pay => ⟨7,a.payer,a.recipient,v⟩
  | .withdraw => ⟨4,a.payer,0,v⟩

def lead (a : Parties) : Tag → Bytes
  | .grant => [103,114,97,110,116,32] ++ a.fromName ++ [32]
  | .deposit => [100,101,112,111,115,105,116,32] ++ a.fromName ++ [32]
  | .pay => [112,97,121,32] ++ a.fromName ++ [32] ++ a.toName ++ [32]
  | .withdraw => [119,105,116,104,100,114,97,119,32] ++ a.fromName ++ [32]

def identify : Bytes → Option Tag
  | 103 :: _ => some .grant
  | 100 :: _ => some .deposit
  | 112 :: _ => some .pay
  | 119 :: _ => some .withdraw
  | _ => none

def decimal (n : Nat) := (Nat.toDigits 10 n).map fun c => UInt8.ofNat c.toNat
def accumulate (n : Nat) (b : UInt8) := n * 10 + (b.toNat - 48)

theorem digit (n : Nat) (h : n < 10) :
    (UInt8.ofNat n.digitChar.toNat).toNat - 48 = n := by
  exact (show ∀ d : Fin 10, (UInt8.ofNat d.val.digitChar.toNat).toNat - 48 = d.val from
    by decide +kernel) ⟨n,h⟩

theorem number (n : Nat) : (decimal n).foldl accumulate 0 = n := by
  induction n using Nat.strongRecOn with
  | ind n ih =>
    unfold decimal
    rw [Nat.toDigits_eq_ite (by decide : 1 < 10)]
    split
    · rename_i small
      simpa only [List.map_cons,List.map_nil,List.foldl_cons,List.foldl_nil,accumulate,
        Nat.zero_mul,Nat.zero_add] using digit n small
    · rename_i large
      have recStep := ih (n/10) (by omega)
      unfold decimal at recStep
      rw [List.map_append,List.foldl_append,recStep]
      change n / 10 * 10 + ((UInt8.ofNat (n % 10).digitChar.toNat).toNat - 48) = n
      rw [digit _ (by omega)]
      omega

theorem width (v : UInt64) : (decimal v.toNat).length ≤ 20 := by
  rw [decimal,List.length_map,Nat.length_toDigits_le_iff (by decide) (by decide)]
  exact Nat.lt_trans v.toNat_lt (by decide)

theorem identity (a : Parties) (x y : Tx) : event a x = event a y ↔ x = y := by
  obtain ⟨k,n⟩ := x
  obtain ⟨j,m⟩ := y
  cases k <;> cases j <;> simp [event,UInt64.toNat_inj]

def line (a : Parties) (t : Tx) : Bytes :=
  lead a t.tag ++ (decimal t.amount.toNat ++ [10])

def guess (a : Parties) (b : Bytes) : Option Tx := do
  let k ← identify b
  let body := (b.drop (lead a k).length).dropLast
  if body.length ≤ 20 then
    let v := body.foldl accumulate 0
    if v < UInt64.size then some ⟨k, UInt64.ofNat v⟩ else none
  else none

def parse (a : Parties) (b : Bytes) : Option Tx :=
  (guess a b).filter (fun t => decide (line a t = b))

theorem detected (a : Parties) (t : Tx) : identify (line a t) = some t.tag := by
  obtain ⟨k,v⟩ := t
  cases k <;> rfl

theorem recognized (a : Parties) (t : Tx) : guess a (line a t) = some t := by
  rw [guess,detected]
  simp only [Option.bind_eq_bind,Option.bind_some]
  rw [line,List.drop_left,List.dropLast_concat,ite_eq_left (width t.amount)]
  rw [number,ite_eq_left t.amount.toNat_lt_size,
    UInt64.ofNat_toNat]

theorem parse_iff (a : Parties) (b : Bytes) (t : Tx) :
    parse a b = some t ↔ line a t = b := by
  rw [parse,Option.filter_eq_some_iff,decide_eq_true_eq]
  exact ⟨And.right,fun h => ⟨h ▸ recognized a t,h⟩⟩

theorem unique (a : Parties) (x y : Tx) : line a x = line a y ↔ x = y := by
  constructor
  · intro eq
    apply Option.some.inj
    rw [← recognized a x,← recognized a y,eq]
  · exact congrArg (line a)

end Repack.Codec

run_cmd Rewards.audit [``Repack.Codec.digit,``Repack.Codec.number,``Repack.Codec.width,
  ``Repack.Codec.identity,``Repack.Codec.detected,
  ``Repack.Codec.recognized,``Repack.Codec.parse_iff,``Repack.Codec.unique]
