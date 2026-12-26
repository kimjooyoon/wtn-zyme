import Dispatch
import Support

namespace Approval

open Octets

def Attested (b : Bound) (s : Selector.Support) (r : Zyme.Result) :=
  ∃ (mask goal : UInt64), r = some [(.num,mask),(.num,goal)] ∧
    b.record.chosen = Selector.preference s mask

def Eligible (ρ : Zyme.Inputs) (s : Selector.Support) (i : Selector.Id) :=
  let a := Selector.pair ρ 0 1
  let b := Selector.pair ρ 2 3
  let c := Selector.pair ρ 4 5
  let d := Selector.pair ρ 6 7
  Checks.admitted (Selector.costs a b c d) (Selector.primary i a b c d) ∧
    Selector.evidence s i = true

variable {q : Zyme.Packet} {ρ : Zyme.Inputs} {s : Selector.Support} {b : Bound}
  {p : Policy} {rows : List Record} {i : Selector.Id} {a : Consent}
  {xs rpc reply : Bytes} {σ : Type} {host : Host σ} {state : σ} {plan : Plan}

theorem licensed (cert : Zyme.check q = some ()) (source : Zyme.parseJob q.job = some Selector.graph)
    (ok : Selector.Legal ρ) (bound : Attested b s (Zyme.invoke q ρ)) (i : Selector.Id) :
    Selector.enabled i b.record.chosen = true ↔ Eligible ρ s i := by
  obtain ⟨m,g,output,chosen⟩ := bound
  obtain ⟨x,y,h,_,v⟩ := Selector.rule cert source ok s i
  rw [output, Selector.decideRoute] at h
  obtain ⟨eq,_⟩ := Prod.mk.inj (Option.some.inj h)
  rw [chosen,eq]
  exact v.1

theorem observable : (run p host state plan).calls ≠ [] ↔ ∃ b, plan = .ok (some b) := by
  rcases plan with ⟨code,pos⟩|(_|b) <;> simp [run]

theorem noFallback (yes : plan = .ok (some b)) : (run p host state plan).result ≠ .ok none := by
  intro h
  have silentPlan := (defer h).1
  rw [yes] at silentPlan
  cases silentPlan

theorem execution (cert : Zyme.check q = some ()) (source : Zyme.parseJob q.job = some Selector.graph)
    (ok : Selector.Legal ρ) (evidence : ∀ b, Authorized p rows {a with request := p.digest rpc} xs b →
      Attested b s (Zyme.invoke q ρ)) :
    prepare p rows i a xs rpc = .ok (some b) ↔
      (1 ≤ rpc.length ∧ rpc.length ≤ 1048576) ∧
      Authorized p rows {a with request := p.digest rpc} xs b ∧ Eligible ρ s i := by
  rw [prepared]
  constructor
  · rintro ⟨len,auth,enabled⟩
    exact ⟨len,auth,(licensed cert source ok (evidence b auth) i).mp enabled⟩
  · rintro ⟨len,auth,good⟩
    exact ⟨len,auth,(licensed cert source ok (evidence b auth) i).mpr good⟩

theorem dispatch (cert : Zyme.check q = some ()) (source : Zyme.parseJob q.job = some Selector.graph)
    (ok : Selector.Legal ρ) (evidence : ∀ b, Authorized p rows {a with request := p.digest rpc} xs b →
      Attested b s (Zyme.invoke q ρ)) :
    (run p host state (prepare p rows i a xs rpc)).calls ≠ [] ↔
      (1 ≤ rpc.length ∧ rpc.length ≤ 1048576) ∧
      (∃ b, Authorized p rows {a with request := p.digest rpc} xs b) ∧ Eligible ρ s i := by
  rw [observable]
  constructor
  · rintro ⟨b,yes⟩
    obtain ⟨len,auth,good⟩ := (execution cert source ok evidence).mp yes
    exact ⟨len,⟨b,auth⟩,good⟩
  · rintro ⟨len,⟨b,auth⟩,good⟩
    exact ⟨b,(execution cert source ok evidence).mpr ⟨len,auth,good⟩⟩

theorem endToEnd (cert : Zyme.check q = some ()) (source : Zyme.parseJob q.job = some Selector.graph)
    (ok : Selector.Legal ρ) (evidence : ∀ b, Authorized p rows {a with request := p.digest rpc} xs b →
      Attested b s (Zyme.invoke q ρ)) :
    (run p host state (prepare p rows i a xs rpc)).result = .ok (some reply) ↔
      ∃ b t, ((1 ≤ rpc.length ∧ rpc.length ≤ 1048576) ∧
        Authorized p rows {a with request := p.digest rpc} xs b ∧ Eligible ρ s i) ∧
        host state (call b) = (t,.ok reply) ∧ reply.length = b.record.replyLength ∧
        p.digest reply = b.record.replyPin := by
  simp only [success,execution cert source ok evidence]

end Approval

run_cmd Rewards.audit [``Approval.licensed,``Approval.observable,``Approval.noFallback,
  ``Approval.execution,``Approval.dispatch,``Approval.endToEnd]
