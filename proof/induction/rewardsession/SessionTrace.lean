import Latch

namespace RewardSession

open RewardRead

abbrev Record := Nat × Reply

def replay (planned : Zyme.Result) (seen : Signal) : List Request → List Record
  | [] => []
  | q :: qs => (q.slot,publish q [seen] planned) ::
      replay planned (first (seen :: gates q)) qs

theorem replay_append (planned : Zyme.Result) (seen : Signal) (xs ys : List Request) :
    replay planned seen (xs ++ ys) =
      replay planned seen xs ++ replay planned (first (seen :: xs.flatMap gates)) ys := by
  induction xs generalizing seen with
  | nil => cases seen <;> rfl
  | cons q qs ih =>
    simp only [List.cons_append,replay,List.flatMap_cons,ih]
    rw [← append (seen :: gates q)]
    rfl

theorem denied_tail (planned : Zyme.Result) (fault : Fault) (qs : List Request) :
    replay planned (some fault) qs =
      qs.map fun q => (q.slot,⟨q.id,some fault,false,none⟩) := by
  induction qs with
  | nil => rfl
  | cons q qs ih => simp [replay,first,ih,publish]

theorem poisoned (planned : Zyme.Result) (xs ys : List Request) {f : Fault}
    (hit : first (xs.flatMap gates) = some f) :
    replay planned none (xs ++ ys) =
      replay planned none xs ++ ys.map fun q => (q.slot,⟨q.id,some f,false,none⟩) := by
  rw [replay_append,first,hit,denied_tail]

theorem compiled_replay {p : Zyme.Packet} (ok : Faithful p) (f : Facts) (n : UInt64)
    (route : List Request) (s : Signal) :
    replay (Zyme.invoke p (input f n)) s route = replay (typed (output f n)) s route :=
  congrArg (fun result => replay result s route) (ok.2 f n).2.1

def sample : List (Bool × Signal) → List Signal :=
  List.filterMap (fun (visible,event) => if visible then some event else none)

theorem missed_between_checks (f : Fault) (a b : List (Bool × Signal)) :
    sample (a ++ (false,some f) :: b) = sample (a ++ b) := by
  simp [sample]

theorem cannot_infer_stability (f : Fault) :
    ¬ ∃ test : List Signal → Bool, ∀ timeline : List (Bool × Signal),
      test (sample timeline) = true ↔ clean (timeline.map Prod.snd) := by
  rintro ⟨test,h⟩
  have quiet := (h [(true,none),(true,none)]).mpr (by simp [clean])
  have bad := (h [(true,none),(false,some f),(true,none)]).mp quiet
  simp [clean] at bad

def idle (turn id : Nat) : Request := ⟨turn % 3,id,[],[],[]⟩

def batch (turn id : Nat) := [idle turn id,idle (turn+1) (id+1),idle (turn+2) (id+2)]

structure Sample where
  flags : Facts
  gross : UInt64
  turn : Nat
  within : Bool
  primary : List Signal
  challenge : List Signal
  startup : Signal
  old : List Record
  single : Record
  fresh : List Record

def route (s : Sample) :=
  let active := if s.within then
      { idle s.turn 104 with during := s.primary }
    else { idle s.turn 104 with before := s.primary }
  batch s.turn 100 ++ [idle s.turn 103,active,
    { idle (s.turn+1) 105 with before := s.challenge }] ++ batch (s.turn+2) 106

def agrees (s : Sample) (v : Zyme.Result) :=
  replay v none (route s) = s.old ∧
  replay v none [idle 0 109] = [s.single] ∧
  replay v none (batch s.turn 110) = s.fresh

def checked (s : Sample) : Bool :=
  decide (s.turn < 3 ∧ s.primary.length = 4 ∧ s.challenge.length = 4 ∧
    first s.primary = s.startup ∧ s.startup ≠ none ∧
    first s.challenge ≠ s.startup ∧ first s.challenge ≠ none ∧
    replay (typed (output s.flags s.gross)) none (route s) = s.old ∧
    replay (typed (output s.flags s.gross)) none [idle 0 109] = [s.single] ∧
    replay (typed (output s.flags s.gross)) none (batch s.turn 110) = s.fresh)

structure Verified (p : Zyme.Packet) (s : Sample) : Prop where
  startup : first s.primary = s.startup
  failed : s.startup ≠ none
  changed : first s.challenge ≠ s.startup ∧ first s.challenge ≠ none
  source : agrees s (RewardRead.source p s.flags s.gross)
  machine : agrees s (Zyme.invoke p (input s.flags s.gross))
  semantics : agrees s (Zyme.meaning p (input s.flags s.gross))

theorem verify {p : Zyme.Packet} (ok : Faithful p) {s : Sample} (hit : checked s = true) :
    Verified p s := by
  obtain ⟨_,_,_,start,failed,other,bad,old,single,fresh⟩ := of_decide_eq_true hit
  have model : agrees s (typed (output s.flags s.gross)) := ⟨old,single,fresh⟩
  obtain ⟨src,exe,sem⟩ := ok.2 s.flags s.gross
  exact ⟨start,failed,⟨other,bad⟩,src.symm ▸ model,exe.symm ▸ model,sem.symm ▸ model⟩

theorem exact_rows {p : Zyme.Packet} (ok : Faithful p) {xs : List Sample}
    (seen : xs.all checked = true) : ∀ s ∈ xs, Verified p s :=
  fun _ mem => verify ok (List.all_eq_true.mp seen _ mem)

end RewardSession
