import Origin

namespace RewardRestart

open RewardRead

def pair (m : Nat) : Pair := ⟨m % 2,m / 2 % 2⟩
def stamp (m : Nat) : Stamp := ⟨pair m,pair (m / 4)⟩

structure Observation where
  flags : Facts
  gross : UInt64
  result : List UInt64

structure Sample where
  start : Nat
  used : Nat
  finish : Nat
  obsolete : Nat
  refusal : Nat
  paths : Bool
  prior : Observation
  replay : Observation
  released : Option (List UInt64)

def window (t : Sample) : Window := ⟨pair 0,stamp t.start,stamp t.used,stamp t.finish⟩

def checked (t : Sample) : Bool :=
  decide (t.start < 16 ∧ t.used < 16 ∧ t.finish < 16 ∧
    first (pair 0) (window t).used.versions = t.obsolete ∧ cut (window t) = t.refusal ∧
    endpoints (window t) = t.paths ∧ output t.prior.flags t.prior.gross = t.prior.result ∧
    output t.replay.flags t.replay.gross = t.replay.result ∧
    (if t.refusal = 0 then some t.replay.result else none) = t.released)

def corresponds (p : Zyme.Packet) (o : Observation) :=
  Zyme.invoke p (input o.flags o.gross) = typed o.result

structure Verified (p : Zyme.Packet) (t : Sample) : Prop where
  pinned : first (pair 0) (window t).used.versions = t.obsolete
  refusal : cut (window t) = t.refusal
  paths : endpoints (window t) = t.paths
  prior : corresponds p t.prior
  replay : corresponds p t.replay
  released : read p t.replay.flags t.replay.gross (window t) = t.released.bind typed
  publish : t.released = some t.replay.result ↔ anchored (window t)
  blocked : t.released = none ↔ ¬ anchored (window t)

theorem verify {p : Zyme.Packet} (ok : Faithful p) {t : Sample} (hit : checked t = true) :
    Verified p t := by
  obtain ⟨_,_,_,pinned,refusal,paths,old,new,observed⟩ := of_decide_eq_true hit
  have prev : corresponds p t.prior := by rw [corresponds,(ok.2 ..).2.1,old]
  have next : corresponds p t.replay := by rw [corresponds,(ok.2 ..).2.1,new]
  refine ⟨pinned,refusal,paths,prev,next,?_,?_,?_⟩
  · unfold corresponds at next
    rw [← observed,read,refusal,next]
    split <;> rfl
  · rw [← observed,← exact_cut,refusal]
    split <;> simp [*]
  · rw [← observed,← exact_cut,refusal]
    split <;> simp [*]

theorem exact_rows {p : Zyme.Packet} (ok : Faithful p) {xs : List Sample}
    (seen : xs.all checked = true) : ∀ t ∈ xs, Verified p t :=
  fun _ h => verify ok (List.all_eq_true.mp seen _ h)

end RewardRestart
