import Streaming
import TapeWire

namespace TapeProof
open Book

def widths := [1,6,6,1,4,4,6,6,6,6,6]

def Fit : List Nat → Row → Prop
  | [],[] => True
  | w::ws,n::ns => n < 256 ^ w ∧ Fit ws ns
  | _,_ => False

def Narrow (s : State) := ∀ k, assets s k < 256 ^ 6

theorem success_fit {s : State} (h : Narrow s) (claims : ∀ i, (s.claim i).fits)
    {e : Event} (who : e.who < limit) (arg : e.arg < limit) :
    Fit widths (success s e) := by
  have hf : s.fees.free < 256 ^ 6 := Nat.lt_of_le_of_lt (fees_bound s .free) (h .free)
  have he : s.fees.earned < 256 ^ 6 := Nat.lt_of_le_of_lt (fees_bound s .earned) (h .earned)
  have hw := Nat.lt_of_le_of_lt (withdrawn_bound s) (h .earned)
  have pf : (s.balance e.who).free < 256 ^ 6 :=
    Nat.lt_of_le_of_lt (balances_bound who .free) (h .free)
  have pe : (s.balance e.who).earned < 256 ^ 6 :=
    Nat.lt_of_le_of_lt (balances_bound who .earned) (h .earned)
  have qf : (s.balance e.arg).free < 256 ^ 6 :=
    Nat.lt_of_le_of_lt (balances_bound arg .free) (h .free)
  have qe : (s.balance e.arg).earned < 256 ^ 6 :=
    Nat.lt_of_le_of_lt (balances_bound arg .earned) (h .earned)
  have reward : (s.claim e.arg).reward.free < 256 ^ 4 ∧ (s.claim e.arg).reward.earned < 256 ^ 4 :=
    claim_width (claims e.arg)
  have phase : (s.claim e.arg).phase < 256 ^ 1 := by cases s.claim e.arg <;> simp [Claim.phase]
  unfold success
  split <;> split <;> simp only [widths,Fit,hf,he,hw,pf,pe,qf,qe,reward.1,reward.2,phase] <;> decide

theorem failure_fit : Fit widths failed := by
  simp [Fit,widths,failed,List.replicate_succ]

theorem step_fit (s : State) (e : Event) (h : Narrow (after s e))
    (claims : ∀ i, ((after s e).claim i).fits) : Fit widths (step s e).2 := by
  by_cases ok : allowed s e = true
  · rw [(accepted ok).2]
    simp [allowed] at ok
    exact success_fit h claims ok.1.1 ok.1.2.1
  · rw [(failed_iff s e).mpr (by simpa using ok)]
    exact failure_fit

theorem trace_fit {s : State} {b : Nat} (h : Bounded s b)
    (claims : ∀ i, (s.claim i).fits) (es : List Event)
    (bound : b + es.length * cap < 256 ^ 6) :
    ∀ r ∈ (run s es).2, Fit widths r := by
  induction es generalizing s b with
  | nil => simp
  | cons e es ih =>
    rw [List.length_cons,Nat.succ_mul,← Nat.add_assoc,Nat.add_right_comm] at bound
    rw [run_cons]
    have next := step_bound h e
    have good := fits_step claims e
    have safe : Narrow (after s e) := fun k => Nat.lt_of_le_of_lt (next k) (by omega)
    exact List.forall_mem_cons.mpr ⟨step_fit s e safe good,ih next good bound⟩

theorem capacity {n : Nat} (len : n ≤ limit) : n * cap < 256 ^ 6 :=
  Nat.lt_of_le_of_lt (Nat.mul_le_mul_right cap len) (by decide)

theorem appended_fit (log es : List Event) (len : log.length + es.length ≤ limit) :
    ∀ r ∈ (run (run {} log).1 es).2, Fit widths r := by
  apply trace_fit (run_bound initial_bound log) (fits_trace log)
  rw [Nat.zero_add,← Nat.add_mul]
  exact capacity len

theorem history_bound (log : List Event) (len : log.length ≤ limit) :
    Narrow (run {} log).1 := by
  have b := run_bound initial_bound log
  rw [Nat.zero_add] at b
  exact fun k => Nat.lt_of_le_of_lt (b k) (capacity len)

theorem inspect_fit (log : List Event) (len : log.length ≤ limit) (e : Event) :
    Fit widths (Streaming.inspect (run {} log).1 e) := by
  unfold Streaming.inspect
  split
  · rename_i a
    have ok := a.2
    simp [allowed] at ok
    exact success_fit (history_bound log len) (fits_trace log) ok.1.1 ok.1.2.1
  · exact failure_fit

theorem compact_aligned (log : List Event) :
    Aligned (run {} log).1 (Streaming.replay {} log) :=
  Streaming.replay_aligned ⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩ log

theorem inspect_equal (log : List Event) (e : Event) :
    Streaming.inspect (Streaming.replay {} log) e = Streaming.inspect (run {} log).1 e := by
  have a := compact_aligned log
  simp only [Streaming.inspect,a.accepts,a.reply]

end TapeProof
