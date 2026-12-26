import Revision
import MatchedRead

namespace RewardRevision

open Book Rewards RewardResume RewardFlow Octets
open MatchedBridge (View sample Observed observed_view refusal Fault)

def extra (a : Authority) (s : Store) (e : Evidence) :=
  (Matched.append a s s.log [e.p.event]).1

theorem unbound {j : Journal} {e : Evidence} {a : Authority} {s : Store}
    (v : verdict j e = 0) (yes : refusal a s s.log [e.p.event] = none) :
    let t := (extra a s e).snapshot
    (t.balance e.p.payer).total + e.p.gross = (s.snapshot.balance e.p.payer).total ∧
    (t.balance e.p.recipient).total = (s.snapshot.balance e.p.recipient).total + e.p.net ∧
    t.fees.total = s.snapshot.fees.total + e.p.charge ∧
    (s.snapshot.balance e.p.recipient).total < (t.balance e.p.recipient).total := by
  have ok := MatchedBridge.committed yes
  have clean := ok.clean
  have replay := ok.replay
  rw [run_cons,run_nil] at clean replay
  have allowedNow : allowed s.snapshot e.p.event = true := by
    cases h : allowed s.snapshot e.p.event with
    | true => rfl
    | false => exact False.elim (clean (by simp [(failed_iff _ _).mpr h]))
  obtain ⟨_,_,_,debit,credit,cost⟩ := pay allowedNow
  obtain ⟨rate,positive,split⟩ := of_decide_eq_true (((valid j e).mp v).2.2.2.2.1)
  unfold extra
  rw [replay]
  simp only [Payment.event]
  omega

structure Sample where
  prior : Bytes
  current : Bytes
  payment : Evidence
  priorCodes : Row
  currentCodes : Row
  statuses : List (Option Fault)
  before : View
  committed : View
  repeated : View

def gate : Authority := ⟨fun x => decide (x.op = 7 ∧ x.who = 1 ∧ x.arg = 2),100⟩
def actors := [1,2]
def host (c : Capture) : Store := ⟨log c,100,1⟩
def submitOnce (c : Capture) (p : Sample) := propose gate (host c) c p.prior p.payment

def outcomes (c d : Capture) (p : Sample) :=
  let es := [p.payment.p.event]
  [refusal gate (host c) (log c) es,
   refusal gate (host d) (log c) es,
   refusal gate {host d with balance := 99} (log c) es,
   refusal gate (host d) (log d) es]

def decisions (c : Capture) (e : Evidence) :=
  codes c.final [e,{e with row := (step c.final.book e.p.event).2}]

def checked (c d : Capture) (p : Sample) :=
  decide (c.checked = true ∧ d.checked = true ∧ transfers c.pre = [] ∧ transfers d.pre = [] ∧
    p.payment.p.key ∈ d.ids ∧ log d = log c ++ [p.payment.p.event] ∧
    approved c p.prior p.payment = true ∧ p.current = wire d ∧
    (∀ x ∈ pack d.source d.ids, x < UInt64.size) ∧
    p.priorCodes = [0,2] ∧ p.currentCodes = [2,2] ∧
    decisions c p.payment = p.priorCodes ∧ decisions d p.payment = p.currentCodes ∧
    p.statuses = [none,some (19,0),some (18,0),none] ∧ outcomes c d p = p.statuses ∧
    sample (host c) actors = p.before ∧ sample (host d) actors = p.committed ∧
    sample (extra gate (host d) p.payment) actors = p.repeated)

structure Verified (q : Zyme.Packet) (c d : Capture) (p : Sample) : Prop where
  prior : c.Verified q
  current : d.Verified q
  statuses : outcomes c d p = p.statuses ∧ p.statuses = [none,some (19,0),some (18,0),none]
  recovered : decisions c p.payment = p.priorCodes ∧ p.priorCodes = [0,2] ∧
    decisions d p.payment = p.currentCodes ∧ p.currentCodes = [2,2]
  granted : (submitOnce c p).2 = true
  appended : (submitOnce c p).1.log = (host d).log
  resumed : openBytes d p.current = some d.final
  rejected : propose gate (host d) c p.prior p.payment = (host d,false)
  refreshed : ∀ row, propose gate (host d) d p.current {p.payment with row} = (host d,false)
  oldView : Observed (host c) actors p.before
  newView : Observed (submitOnce c p).1 actors p.committed
  extraView : Observed (extra gate (host d) p.payment) actors p.repeated
  excess : ((host d).snapshot.balance p.payment.p.recipient).total <
    ((extra gate (host d) p.payment).snapshot.balance p.payment.p.recipient).total

theorem verify {q : Zyme.Packet} (cert : Zyme.check q = some ())
    (hot : Adaptive.Direct.detects q 4 [] 255 = true)
    {c d : Capture} {p : Sample} (ok : checked c d p = true) :
    Verified q c d p := by
  obtain ⟨cold,live,base,funded,seen,next,pre,wireEq,fit,first,again,
    forecast,recovered,statuses,run,oldView,newView,extraView⟩ :=
    of_decide_eq_true ok
  have raw := run.trans statuses
  simp only [outcomes,List.cons.injEq,and_true] at raw
  have grant : (propose gate (host c) c p.prior p.payment).2 = true := by
    rw [propose,ite_eq_left pre,MatchedBridge.decision,raw.1]
    rfl
  have append : (submitOnce c p).1.log = (host d).log :=
    (accepted grant).2.2.1.trans next.symm
  have observe : sample (submitOnce c p).1 actors = p.committed := by
    unfold sample MatchedBridge.output Store.snapshot
    rw [append]
    exact newView
  have conflict : log c ≠ (host d).log := by
    change log c ≠ log d
    rw [next]
    simp
  have v := ((local_check cold base).mp pre).2.2
  have ids : ∀ i ∈ actors, i < limit := by decide
  exact ⟨RewardFlow.verified cert hot cold,RewardFlow.verified cert hot live,⟨run,statuses⟩,
    ⟨forecast,first,recovered,again⟩,grant,append,
    (precise live funded _ _).mpr ⟨fit,wireEq,rfl⟩,stale conflict,
    fun _ => duplicate live funded seen,observed_view ids oldView,observed_view ids observe,
    observed_view ids extraView,(unbound v raw.2.2.2).2.2.2⟩

end RewardRevision
