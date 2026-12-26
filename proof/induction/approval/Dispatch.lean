import Authorize

namespace Approval

open Octets

structure Call where
  argv : List Nat
  wire : Bytes
  deriving DecidableEq

def call (b : Bound) : Call := ⟨[3,b.record.consent.buyer,3],b.wire⟩

abbrev Plan := Check (Option Bound)
abbrev Result := Check (Option Bytes)

def lower (p : Policy) (rows : List Record) (i : Selector.Id) (a : Consent) (xs : Bytes) : Plan :=
  match bind p rows a xs with
  | .fault code pos => .fault code pos
  | .ok b => if Selector.enabled i b.record.chosen then .ok (some b) else .ok none

def prepare (p : Policy) (rows : List Record) (i : Selector.Id) (a : Consent)
    (xs rpc : Bytes) : Plan :=
  if 1 ≤ rpc.length ∧ rpc.length ≤ 1048576 then
    lower p rows i {a with request := p.digest rpc} xs
  else .fault 4 1

def verify (p : Policy) (b : Bound) : Check Bytes → Result
  | .fault code pos => .fault code pos
  | .ok reply =>
    if reply.length = b.record.replyLength ∧ p.digest reply = b.record.replyPin
    then .ok (some reply) else .fault 31 3

abbrev Host (σ : Type) := σ → Call → σ × Check Bytes

structure Receipt (σ : Type) where
  state : σ
  calls : List Call
  result : Result
  deriving DecidableEq

variable {σ : Type}

def run (p : Policy) (host : Host σ) (s : σ) : Plan → Receipt σ
  | .fault code pos => ⟨s,[],.fault code pos⟩
  | .ok none => ⟨s,[],.ok none⟩
  | .ok (some b) =>
    let reply := host s (call b)
    ⟨reply.1,[call b],verify p b reply.2⟩

variable {p : Policy} {rows : List Record} {i : Selector.Id} {a : Consent}
  {xs rpc reply : Bytes} {b : Bound} {host : Host σ} {s t : σ} {plan : Plan}

theorem lowered : lower p rows i a xs = .ok (some b) ↔
    Authorized p rows a xs b ∧ Selector.enabled i b.record.chosen = true := by
  rw [←authorized]
  unfold lower
  cases h : bind p rows a xs with
  | fault => simp
  | ok bound =>
    by_cases flag : Selector.enabled i bound.record.chosen = true
    · simp [flag]
      rintro rfl
      exact flag
    · simp [flag]
      rintro rfl
      simpa using flag

theorem retained : lower p rows i a xs = .ok none ↔
    ∃ b, Authorized p rows a xs b ∧ Selector.enabled i b.record.chosen = false := by
  simp only [← authorized]
  unfold lower
  cases h : bind p rows a xs with
  | fault => simp
  | ok bound => simp

theorem prepared : prepare p rows i a xs rpc = .ok (some b) ↔
    (1 ≤ rpc.length ∧ rpc.length ≤ 1048576) ∧
      Authorized p rows {a with request := p.digest rpc} xs b ∧
      Selector.enabled i b.record.chosen = true := by
  unfold prepare
  by_cases ok : 1 ≤ rpc.length ∧ rpc.length ≤ 1048576
  · rw [ite_eq_left ok,lowered]
    exact (and_iff_right ok).symm
  · rw [ite_eq_right ok]
    constructor
    · intro h; contradiction
    · intro h; exact (ok h.1).elim

theorem consented (yes : prepare p rows i a xs rpc = .ok (some b)) :
    b.record ∈ rows ∧ b.record.consent = {a with request := p.digest rpc} ∧
      (call b).argv = [3,a.buyer,3] := by
  obtain ⟨inside,equal,_⟩ := unique (authorized.mpr (prepared.mp yes).2.1)
  exact ⟨inside,equal,by rw [call,equal]⟩

theorem budget (p : Policy) (host : Host σ) (s : σ) (plan : Plan) :
    (run p host s plan).calls.length ≤ 1 := by
  rcases plan with ⟨code,pos⟩|(_|b) <;> simp [run]

theorem silent (none : (run p host s plan).calls = []) : (run p host s plan).state = s := by
  rcases plan with ⟨code,pos⟩|(_|b) <;> simp_all [run]

theorem defer (none : (run p host s plan).result = .ok Option.none) :
    plan = .ok Option.none ∧ run p host s plan = ⟨s,[],.ok Option.none⟩ := by
  rcases plan with ⟨code,pos⟩|(_|b)
  · contradiction
  · exact ⟨rfl,rfl⟩
  · simp only [run,verify] at none
    split at none
    · contradiction
    · split at none <;> cases none

theorem once (yes : plan = .ok (some b)) :
    run p host s plan =
      ⟨(host s (call b)).1,[call b],verify p b (host s (call b)).2⟩ := by
  rw [yes,run]

theorem hostFailure {code pos : Nat} (yes : plan = .ok (some b))
    (fault : host s (call b) = (t,.fault code pos)) :
    run p host s plan = ⟨t,[call b],.fault code pos⟩ := by
  rw [once yes,fault]
  rfl

theorem wrongReply (yes : plan = .ok (some b)) (returned : host s (call b) = (t,.ok reply))
    (bad : reply.length ≠ b.record.replyLength ∨ p.digest reply ≠ b.record.replyPin) :
    run p host s plan = ⟨t,[call b],.fault 31 3⟩ := by
  rw [once yes,returned]
  simp only [verify]
  rw [ite_eq_right (fun h => bad.elim (fun ne => ne h.1) (fun ne => ne h.2))]

theorem success : (run p host s plan).result = .ok (some reply) ↔
    ∃ b t, plan = .ok (some b) ∧ host s (call b) = (t,.ok reply) ∧
      reply.length = b.record.replyLength ∧ p.digest reply = b.record.replyPin := by
  constructor
  · intro ok
    rcases plan with ⟨code,pos⟩|(_|b)
    · contradiction
    · simp [run] at ok
    · obtain ⟨t,result,eq⟩ : ∃ t result, host s (call b) = (t,result) :=
        ⟨_,_,(Prod.eta (host s (call b))).symm⟩
      rw [run,eq] at ok
      cases result with
      | fault => contradiction
      | ok bytes =>
        change verify p b (.ok bytes) = .ok (some reply) at ok
        rw [verify] at ok
        split at ok
        · rename_i matchReply
          cases ok
          exact ⟨b,t,rfl,eq,matchReply⟩
        · contradiction
  · rintro ⟨b,t,rfl,eq,valid⟩
    rw [run,eq]
    exact ite_eq_left valid

theorem readOnly (unchanged : ∀ req, (host s req).1 = s) :
    (run p host s plan).state = s := by
  rcases plan with ⟨code,pos⟩|(_|b)
  · rfl
  · rfl
  · exact unchanged _

end Approval

run_cmd Rewards.audit [``Approval.lowered,``Approval.retained,``Approval.prepared,
  ``Approval.consented,``Approval.budget,``Approval.silent,``Approval.defer,
  ``Approval.once,``Approval.hostFailure,``Approval.wrongReply,``Approval.success,
  ``Approval.readOnly]
