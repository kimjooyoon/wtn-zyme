import ReceiptReplay
import Boundary

namespace RewardFlow

open Adaptive Book Rewards

def inputs (xs : List Event) : List Scan.Input :=
  xs.map fun e => .inr (Direct.wire e)

def entries (i : Nat) : List Event → List Row → List Entry
  | e :: es, r :: rs => ⟨i,e,r⟩ :: entries (i+1) es rs
  | _,_ => []

def visible (xs : List Event) (rs : List Row) : Scan.Trace :=
  ⟨xs.length,entries 0 xs rs,.inr ⟨[],rs.getLast?.getD failed,xs.length,xs.length⟩⟩

def sink : Scan.Sink := fun _ => none

theorem exact_entries (i : Nat) (xs : List Event) (rs : List Row) (len : rs.length = xs.length) :
    (entries i xs rs).map Entry.event = xs ∧ (entries i xs rs).map Entry.receipt = rs := by
  induction xs generalizing i rs with
  | nil => cases rs <;> simp_all [entries]
  | cons e es ih =>
    cases rs with
    | nil => simp at len
    | cons r rs =>
      have tail := ih (i+1) rs (by simpa using len)
      simp [entries,tail.1,tail.2]

theorem observe (s : State) (i : Nat) (prev : Row) (acc : List Entry) (xs : List Event)
    (routed : ∀ e ∈ xs, gate 255 e = true)
    (small : i + xs.length ≤ limit) (pos : i + xs.length ≠ 0) :
    let rs := (run s xs).2
    Scan.loop step 255 0 sink s i prev acc (inputs xs) =
      ⟨i+xs.length,acc.reverse ++ entries i xs rs,
        .inr ⟨[],rs.getLast?.getD prev,i+xs.length,i+xs.length⟩⟩ := by
  induction xs generalizing s i prev acc with
  | nil =>
    simp only [List.length_nil,Nat.add_zero] at pos
    simp [Scan.loop,inputs,entries,pos]
  | cons e es ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp routed
    rw [List.length_cons] at small
    have ok := Scan.accept head (idx:=i) (by omega)
    have rest := ih (after s e) (i+1) (step s e).2 (⟨i,e,(step s e).2⟩ :: acc) tail
      (by omega) (by omega)
    change Scan.loop step 255 0 sink s i prev acc (.inr (Direct.wire e) :: inputs es) = _
    rw [Scan.loop,ok,run_cons]
    simp only [show (0:Nat) < 2 by decide,ite_true,sink,entries,List.getLast?_cons]
    simp [after,Nat.add_assoc,Nat.add_comm 1] at rest
    simpa [sink,after,Nat.add_assoc,Nat.add_comm 1] using rest

theorem simulate (xs : List Event) (h : admissible xs = true)
    (g : ∀ e ∈ xs, gate 255 e = true) :
    Scan.scan step 11 255 0 sink {} (inputs xs) = visible xs (run {} xs).2 := by
  obtain ⟨pos,len⟩ := of_decide_eq_true (Bool.and_eq_true_iff.mp h).1
  simpa [visible,Scan.scan,failed] using
    observe {} 0 failed [] xs g (by omega) (by omega)

def ready (pre : List Event) : Bool :=
  pre.all fun e => e.fits && gate 255 e

theorem bounded {source : Nat} {pre : List Event} {es : List Evidence}
    (ok : ready pre = true) (len : (batch source pre es).length ≤ limit)
    (pos : (batch source pre es).length ≠ 0) :
    admissible (batch source pre es) = true ∧ ∀ e ∈ batch source pre es, gate 255 e = true := by
  have all : ∀ e ∈ batch source pre es, e.fits = true ∧ gate 255 e = true := by
    intro e mem
    rcases List.mem_append.mp mem with before | after
    · exact Bool.and_eq_true_iff.mp (List.all_eq_true.mp ok e before)
    · obtain ⟨v,good,rfl⟩ := List.mem_map.mp after
      exact ⟨fits _ _ good,by simp [gate,Payment.event]; decide⟩
  exact ⟨Bool.and_eq_true_iff.mpr ⟨decide_eq_true (by omega),
    List.all_eq_true.mpr fun e h => (all e h).1⟩,fun e h => (all e h).2⟩

def agrees (q : Zyme.Packet) (xs : List Event) (out : Scan.Trace) :=
  Scan.Agreement q step {} 255 0 sink (inputs xs) out ∧
  Scan.scan compact 11 255 0 sink {} (inputs xs) = out

theorem compiled {q : Zyme.Packet} (valid : Zyme.check q = some ())
    (direct : Direct.detects q 4 [] 255 = true) (source : Nat) (pre : List Event)
    (es : List Evidence) (ok : ready pre = true) (len : (batch source pre es).length ≤ limit)
    (pos : (batch source pre es).length ≠ 0) :
    let xs := batch source pre es
    let rs := expected source pre es
    Certified xs rs ∧ agrees q xs (visible xs rs) := by
  obtain ⟨safe,gate⟩ := bounded ok len pos
  have same := congrArg Prod.snd (projected source pre es)
  refine ⟨certify _ _ safe same,Scan.receipt valid direct ?_ ?_⟩
  · intro i mem
    obtain ⟨e,he,rfl⟩ := List.mem_map.mp mem
    have h := List.all_eq_true.mp (Bool.and_eq_true_iff.mp safe).2 e he
    simpa [Scan.Fits,Direct.wire,Event.fits] using h
  · rw [simulate _ safe gate,same]

def decode (pre : List Event) (ks : List (Nat × Nat)) (trace : Scan.Trace) :=
  List.zipWith recover ks ((trace.attempts.map Entry.event).drop pre.length)

theorem recover_trace (source : Nat) (pre : List Event) (es : List Evidence) :
    let posts := selected (initial source pre) es
    decode pre (keys posts) (visible (batch source pre es) (expected source pre es)) =
      posts.map Evidence.p := by
  have len := row_count {} (batch source pre es)
  rw [projected] at len
  have log := (exact_entries 0 (batch source pre es) (expected source pre es) len).1
  simp only [decode,visible,log]
  rw [batch,List.drop_left]
  exact recover_all _ _

end RewardFlow
