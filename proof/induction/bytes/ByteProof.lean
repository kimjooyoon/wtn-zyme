import Faults
import LivePrice

namespace Octets

open Price

abbrev active := specialized Price.pricing Price.spending
abbrev original := program Price.packet Price.sample

theorem live (mode : Bool) :
    exchange (active mode) mode = exchange (original mode) mode ∧
    exchange (active mode) mode = exchange (reference mode) mode :=
  equivalent Price.price_semantics Price.spend_semantics mode

theorem live_serve (mode : Bool) : serve (active mode) mode = serve (reference mode) mode := by
  unfold active specialized reference
  rw [group_same (compiled_step price_semantics) (compiled_charge spend_semantics)]

theorem byte_semantics {mode : Bool} {fmt : Bin} {xs : List Group}
    (ready : Ready mode xs) (adm : admissible fmt (pack mode xs)) :
    exchange (active mode) mode (frame mode fmt (pack mode xs)) =
      some (render mode (dispatch (source Price.packet) (sourceCharge Price.sample) mode xs)) :=
  compiled_frame price_semantics spend_semantics ready adm

theorem singleton (k : Handler) (mode : Bool) {x : Group} {fmt : Bin} {ws : List Nat}
    (canon : canonical mode x.earned x.has) (adm : admissible fmt (encode mode x))
    (result : k x = .ok ws) :
    exchange k mode (frame mode fmt (encode mode x)) = some (frame mode .long (output ws)) := by
  have validX : valid mode x := by
    have size := admitted_payload adm
    rw [encode_size] at size
    unfold limit at size
    exact ⟨by omega,canon⟩
  have ready : Ready mode [x] := ready_cons.mpr ⟨validX,by simp [Ready]⟩
  have eq : pack mode [x] = encode mode x := by simp [pack]
  have small : ¬ size mode 0 > limit := by cases mode <;> decide
  rw [exchange,exact_frame k mode adm,← eq,complete k ready,batch,entry,ite_eq_right small,result]
  simp only [batch,join,List.append_nil]
  rfl

def funded (xs : List Entry) (p : Book.Coins) : Group :=
  ⟨xs,UInt64.ofNat p.earned,UInt64.ofNat p.total⟩

theorem escrow {s : Book.State} {who id : Nat} {fmt : Bin} (xs : List Entry)
    (flags : xs.all enabled = true)
    (offer : Book.allowed s ⟨5,who,id,(amount (0,0) xs).1⟩ = true)
    (funds : (s.balance who).total < Grouped.limit)
    (adm : admissible fmt (encode true (funded xs (s.balance who)))) :
    let cost := (amount (0,0) xs).1
    let stake := (amount (0,0) xs).2
    let p := s.balance who
    let t := Book.after s ⟨5,who,id,cost⟩
    let d := (t.claim id).reward
    exchange (active true) true (frame true fmt (encode true (funded xs p))) =
      some (frame true .long (output
        [cost,stake,p.total,cost+stake-p.total,1,d.free,d.earned])) ∧
    Book.plus (t.balance who) d = p := by
  obtain ⟨price,restored⟩ := grouped_offer price_semantics spend_semantics xs flags offer funds
  exact ⟨singleton _ true (Or.inl rfl) adm price,restored⟩

theorem incomplete_before_flag :
    stream (reference false) false ([2,0,0,0] ++ itemBytes (2,2)) = .error 9 0 ∧
    stream (reference false) false ([2,0,0,0] ++ itemBytes (2,2) ++ itemBytes (1,0)) =
      .error 27 0 := by decide +kernel

theorem endian :
    stream (reference false) false (field false 4 1 ++ itemBytes (5,0)) = .ok [5,5] ∧
    stream (reference false) false (field true 4 1 ++ itemBytes (5,0)) = .error 9 0 :=
  by decide +kernel

theorem empty :
    stream (reference false) false [] = .ok [] ∧
    stream (reference false) false [0,0,0,0] = .ok [0,0] ∧
    stream (reference true) true [0,0,0,0] = .error 9 0 := by decide +kernel

structure Witness where
  mode : Bool
  request : Bytes
  actual : Bytes

def recorded (x : Witness) :=
  decide (exchange (reference x.mode) x.mode x.request = some x.actual)

def Match (x : Witness) : Prop :=
  exchange (active x.mode) x.mode x.request = some x.actual ∧
  exchange (original x.mode) x.mode x.request = some x.actual

theorem verified {xs : List Witness} (ok : xs.all recorded = true) : ∀ x ∈ xs, Match x := by
  intro x hx
  have yes := of_decide_eq_true (List.all_eq_true.mp ok x hx)
  obtain ⟨sourceEq,specEq⟩ := live x.mode
  rw [Match,← sourceEq,specEq]
  exact ⟨yes,yes⟩

end Octets
