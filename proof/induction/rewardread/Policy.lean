import Closure
import Rewards

namespace RewardRead

open Zyme

structure Facts where
  published : Bool
  own : Bool
  retracted : Bool
  exists_ : Bool
  given : Bool
  payer : Bool
  recipient : Bool
  distinct : Bool
  same : Bool

def input (f : Facts) (n : UInt64) : Inputs := fun i =>
  match i.toNat with
  | 0 => f.published.toUInt64
  | 1 => f.own.toUInt64
  | 2 => f.retracted.toUInt64
  | 3 => f.exists_.toUInt64
  | 4 => f.given.toUInt64
  | 5 => f.payer.toUInt64
  | 6 => f.recipient.toUInt64
  | 7 => f.distinct.toUInt64
  | 8 => f.same.toUInt64
  | _ => n

def charge (n : UInt64) := UInt64.ofNat (Book.fee n.toNat)
def net (n : UInt64) := n - charge n

def qualified (f : Facts) (n : UInt64) :=
  f.given && f.payer && f.recipient && f.distinct && decide (Book.fee n.toNat < n.toNat)

def classify (p o r x valid same : Bool) : UInt64 :=
  if !p then 0 else if !o then 1 else if !x then (if r then 3 else 2)
  else if !valid then 4 else if !same then 5 else 6

def status (f : Facts) (n : UInt64) :=
  classify f.published f.own f.retracted f.exists_ (qualified f n) f.same

def payload (s n : UInt64) : List UInt64 :=
  if s = 6 then [6,n,charge n,net n] else [s,0,0,0]

def output (f : Facts) (n : UInt64) := payload (status f n) n

def typed (xs : List UInt64) : Result := some (xs.map fun x => (.num,x))

theorem fee_exact (n : UInt64) : (charge n).toNat = Book.fee n.toNat := by
  exact UInt64.toNat_ofNat_of_lt' (Nat.lt_of_le_of_lt (Book.fee_ceiling _).2.2.1 n.toNat_lt_size)

theorem fee_le (n : UInt64) : charge n ≤ n := by
  rw [UInt64.le_iff_toNat_le,fee_exact]
  exact (Book.fee_ceiling _).2.2.1

theorem conserved (n : UInt64) : (charge n).toNat + (net n).toNat = n.toNat := by
  rw [net,UInt64.toNat_sub_of_le _ _ (fee_le n)]
  exact Nat.add_sub_of_le (UInt64.le_iff_toNat_le.mp (fee_le n))

theorem visible (f : Facts) (n : UInt64) :
    status f n = 6 ↔ f.published ∧ f.own ∧ f.exists_ ∧ f.given ∧ f.payer ∧
      f.recipient ∧ f.distinct ∧ f.same ∧ Book.fee n.toNat < n.toNat := by
  simp only [status,classify,qualified]
  repeat' split <;> simp_all
  all_goals grind

theorem private_row (f : Facts) (n : UInt64) (hidden : status f n ≠ 6) :
    output f n = [status f n,0,0,0] := by simp [output,payload,hidden]

theorem retract (f : Facts) (n : UInt64) (paid : f.exists_ = true) (r : Bool) :
    output {f with retracted := r} n = output f n := by
  simp [output,status,classify,paid,qualified]

theorem authorized_row {s : Rewards.Journal} {e : Rewards.Evidence}
    (accepted : Rewards.verdict s e = 0) (size : e.p.gross < UInt64.size)
    (r : Bool) :
    let f : Facts := ⟨true,decide (e.q.author = e.q.reader),r,true,
      decide (e.p.given = 1),decide (e.p.payer ≠ 0),decide (e.p.recipient ≠ 0),
      decide (e.p.payer ≠ e.p.recipient),decide (e.p.recipient = e.q.author)⟩
    output f (UInt64.ofNat e.p.gross) =
      [6,UInt64.ofNat e.p.gross,UInt64.ofNat e.p.charge,UInt64.ofNat e.p.net] := by
  obtain ⟨_,_,given,sponsor,author,reader,different,_⟩ := Rewards.authorized accepted
  obtain ⟨_,_,review,_,split,_⟩ := (Rewards.valid _ _).mp accepted
  obtain ⟨rate,pos,total⟩ := of_decide_eq_true split
  obtain ⟨_,_,_,ap,_,sp,_⟩ := of_decide_eq_true review
  have ok : Book.fee e.p.gross < e.p.gross := by omega
  have m : net (UInt64.ofNat e.p.gross) = UInt64.ofNat e.p.net := by
    rw [← UInt64.ofNat_toNat (x := net _),net,UInt64.toNat_sub_of_le _ _ (fee_le _),
      fee_exact,UInt64.toNat_ofNat_of_lt' size]
    exact congrArg UInt64.ofNat (by omega)
  have nonzero : e.p.recipient ≠ 0 := author ▸ ap
  have supports : e.p.payer ≠ 0 := sponsor ▸ sp
  dsimp only
  rw [output,payload,ite_eq_left]
  · simp [m,charge,rate,UInt64.toNat_ofNat_of_lt' size]
  · apply (visible _ _).mpr
    exact ⟨rfl,decide_eq_true (author.symm.trans reader),rfl,decide_eq_true given,
      decide_eq_true supports,decide_eq_true nonzero,decide_eq_true different,
      decide_eq_true author,by rw [UInt64.toNat_ofNat_of_lt' size]; exact ok⟩

end RewardRead
