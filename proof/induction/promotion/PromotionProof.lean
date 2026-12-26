import Ownership
import PackedPlan

namespace Promotion

abbrev Table := Key → Reuse.Image
abbrev Slot := Nat × Nat × Nat × Nat
abbrev View := Nat × Nat × Nat × List Slot

def view (s : State) : View :=
  (s.history.length, s.pending.map (fun t => t.id + 1) |>.getD 0, weight s.live,
    s.live.map fun e => (e.owner.id,e.calls,e.ready.isSome.toNat,e.cost))

def observations (s : State) : List (List Event) → List View
  | [] => []
  | block :: blocks => view (run s block) :: observations (run s block) blocks

theorem sequential (s : State) (a b : List Event) :
    run s (a ++ b) = run (run s a) b := by
  simp [run]

theorem checkpoint (s : State) (xs : List (List Event)) (block : List Event)
    (tail : List (List Event)) :
    (observations s (xs ++ block :: tail))[xs.length]? =
      some (view (run s (xs.flatten ++ block))) := by
  induction xs generalizing s with
  | nil => rfl
  | cons a xs ih =>
    simp only [List.cons_append,observations,List.length_cons,List.getElem?_cons_succ,
      List.flatten_cons,List.append_assoc,sequential]
    simpa only [sequential] using ih (run s a)

variable {s : State} {t u : Ticket} {table : Table} {q : Zyme.Packet}

def selectPlan (table : Table) (s : State) (t : Ticket) := table (resolve s t).key

theorem schedule (ok : Sound s) (held : Holds s.history t) (events : List Event)
    (cert : Reuse.Certificate q (table t.key)) :
    Reuse.Certificate q (selectPlan table (run s events) t) := by
  rw [selectPlan,interference ok held]
  exact cert

theorem compile_once (ok : Sound s) (k : Key) (cost now : Nat) (events : List Event)
    (cert : Reuse.Certificate q (table k)) :
    Reuse.Certificate q (selectPlan table (run (load s k cost now) events) (acquire s k)) := by
  rw [selectPlan,after_load ok]
  exact cert

structure Executes (q : Zyme.Packet) (img : Reuse.Image) : Prop where
  one : ∀ b, Reuse.scalar img b = Zyme.invoke q
  all : ∀ b wide i groups tail, Reuse.batch img b wide i groups tail =
    Lanes.retire (Zyme.invoke q) i (Lanes.inputs groups tail)
  source : ∀ b wide i groups tail, Reuse.batch img b wide i groups tail =
    Lanes.retire (Lanes.job q) i (Lanes.inputs groups tail)

theorem execute {img : Reuse.Image} (cert : Reuse.Certificate q img) : Executes q img :=
  ⟨fun b => (cert.single b).2,fun b wide i gs tail => (cert.groups b wide i gs tail).2,
    fun b wide i gs tail => (cert.groups b wide i gs tail).1⟩

theorem transparent (before after : List Event) (key : Key) (cost now : Nat)
    (cert : Reuse.Certificate q (table key)) :
    let a := run {} before
    let ticket := acquire a key
    let z := run (load a key cost now) after
    Executes q (selectPlan table z ticket) ∧ Bounded z.live ∧ Sound z := by
  have ok := trace empty before
  exact ⟨execute (compile_once ok _ _ _ _ cert),
    bounded_run (sound_load ok _ _ _) (change_fits ok (bounded before) _ _ _) _,
    trace (sound_load ok _ _ _) _⟩

theorem actual {test : Lanes.Sample} {path : List Event} (held : Holds (run {} path).history t)
    (cert : Reuse.Certificate q (table t.key)) (sample : Lanes.matchesSample q test = true) :
    ∀ b wide, Lanes.answer test (Reuse.batch (selectPlan table (run {} path) t) b wide 0
      (test.groups.map Lanes.load) (test.tail.map Lanes.lookup)) := by
  rw [selectPlan,owner (trace empty path) held]
  exact Reuse.observe cert sample

def wrongSlot (s : State) : State :=
  match s.pending,s.live with
  | some work, x::xs => {s with live := {x with ready := some work}::xs, pending := none}
  | _,_ => s

theorem wrong_owner {x : Entry} {xs : List Entry} (job : s.pending = some t)
    (head : s.live = x::xs) (ne : x.owner.id ≠ t.id) :
    resolve (wrongSlot s) x.owner = t ∧ ¬ Sound (wrongSlot s) := by
  have wrong : (wrongSlot s).live = {x with ready := some t}::xs := by
    simp [wrongSlot,job,head]
  constructor
  · simp [resolve,prepared,resident,wrong,byId]
  · intro ok
    have mem : {x with ready := some t} ∈ (wrongSlot s).live := by simp [wrong]
    have eq : t = x.owner := (ok.entries _ mem).2.2 t rfl
    exact ne (congrArg Ticket.id eq.symm)

theorem detect {args good : List UInt64} (ok : Sound s) (held : Holds s.history t)
    (cert : Reuse.Certificate q (table t.key))
    (expected : Reuse.bad (table t.key) args = some good)
    (unexpected : Reuse.bad (selectPlan table (wrongSlot s) t) args ≠ some good) :
    ¬ Sound (wrongSlot s) ∧
    Reuse.scalar (selectPlan table (wrongSlot s) t) (fun _ => 0) (Lanes.lookup args) ≠
      Zyme.invoke q (Lanes.lookup args) ∧
    Reuse.scalar (selectPlan table (publish s true) t) (fun _ => 0) = Zyme.invoke q := by
  have recorded : (wrongSlot s).history = s.history := by unfold wrongSlot; split <;> rfl
  have clean : (publish s true).history = s.history := by unfold publish; split <;> rfl
  refine ⟨?_,(Reuse.distinguish cert expected unexpected).2,?_⟩
  · intro bad
    have h : Holds (wrongSlot s).history t := recorded.symm ▸ held
    rw [selectPlan,owner bad h] at unexpected
    exact unexpected expected
  · have h : Holds (publish s true).history t := clean.symm ▸ held
    rw [selectPlan,owner (sound_publish ok true) h]
    exact (cert.single _).2

run_cmd Lanes.audit [
  ``holds_bound,``ticket_eq,``append_extends,``issued,``preserve_origin,
  ``retained,``from_trim,``from_adjust,``adjust_owns,``access_owns,
  ``detached,``sound_load,``sound_start,``sound_publish,``invariant,
  ``trace,``empty,``room,``kept,``less,
  ``reduced,``reordered,``unchanged,``rearranged,``add_one,
  ``change_fits,``bounded_step,``bounded_run,``bounded,``separated,
  ``stays_out,``permanent,``no_revival,``no_update,``stale,
  ``isolated,``found,``acquired,``owner,``interference,
  ``after_load,``exact_ttl,``live_at,``expires,``projected,
  ``shared_lookup,``sequential,``checkpoint,``schedule,``compile_once,
  ``execute,``transparent,``actual,``wrong_owner,``detect]

end Promotion
