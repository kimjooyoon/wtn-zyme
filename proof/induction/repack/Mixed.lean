import Bridge

namespace Repack.Codec

open Book

def accounts : Parties := ⟨[97,108,112,104,97],[98,101,116,97],0,1⟩

def initial (grant deposit : UInt64) : List Entry :=
  if grant.toNat = 0 then [(2,⟨.deposit,deposit⟩)]
  else [(2,⟨.grant,grant⟩),(4,⟨.deposit,deposit⟩)]

def first (grant : UInt64) := if grant.toNat = 0 then 6 else 8

def operations : List Tx := [⟨.pay,21⟩,⟨.withdraw,3⟩]

def batch (grant deposit : UInt64) (n : Nat) :=
  repeated (initial grant deposit) (first grant) operations n

def observe (prior : List Nat) (ids : List Nat) (r : Reply) : Option (Nat × List Nat) :=
  (read accounts ids r).map fun es =>
    let (s,i) := settle (seed prior) es
    (i,view s)

theorem project (a : Parties) (base : Nat) (xs : List Tx) :
    events a (numberFrom base xs) = xs.map (event a) := by
  induction xs generalizing base with
  | nil => rfl
  | cons x xs ih =>
    change event a x :: events a (numberFrom (base+1) xs) = _
    rw [List.map_cons,ih]

theorem combine (a : Parties) (xs ys : List Entry) :
    events a (xs ++ ys) = events a xs ++ events a ys :=
  List.map_append

theorem matchesFrame (grant deposit : UInt64) (n : Nat) :
    events accounts (batch grant deposit n) =
      payments grant.toNat deposit.toNat (n+1) := by
  rw [batch,repeated,combine,project,mapCopies,payments]
  unfold initial prefixEvents
  split <;> rfl

theorem observed (prior : List Nat) (grant deposit : UInt64) (n : Nat) (r : Reply)
    (linked : emit accounts 0 (batch grant deposit n) = r) :
    observe prior (nodes (batch grant deposit n)) r =
      some (sample prior grant.toNat deposit.toNat (n+1)) := by
  rw [observe,(read_iff _ _ _).mpr linked,matchesFrame]
  rfl

theorem anySelection (prior : List Nat) (grant deposit : UInt64) (n g cost : Nat) :
    observe prior (nodes (batch grant deposit n))
      (selected accounts (initial grant deposit) (first grant) operations n g cost) =
      some (sample prior grant.toNat deposit.toNat (n+1)) :=
  observed _ _ _ _ _ (chosen ..).symm

end Repack.Codec

run_cmd Rewards.audit [``Repack.Codec.project,``Repack.Codec.combine,``Repack.Codec.matchesFrame,
  ``Repack.Codec.observed,``Repack.Codec.anySelection]
