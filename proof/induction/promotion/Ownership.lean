import Occupancy
import Daemon

namespace Promotion

def Gone (s : State) (t : Ticket) :=
  Holds s.history t ∧ ∀ e ∈ s.live, e.owner.id ≠ t.id

variable {s : State} {t : Ticket} {e : Entry} {k : Key} {i now : Nat}
  {f : Entry → Entry} {pred : Entry → Bool} {move : Bool} {xs : List Entry}

theorem separated (off : ∀ e ∈ xs, e.owner.id ≠ i)
    (same : ∀ e, (f e).owner = e.owner) :
    ∀ e ∈ adjust pred f move xs, e.owner.id ≠ i := by
  intro y hy
  rcases from_adjust hy with old|⟨x,hx,_,rfl⟩
  · exact off _ old
  · rw [same]
    exact off x hx

theorem stays_out (old : Gone s t) (ev : Event) : Gone (step s ev) t := by
  refine ⟨preserve_origin s ev t old.1,?_⟩
  cases ev with
  | build k cost now =>
    simp only [step,load]
    split
    · exact separated old.2 (fun _ => rfl)
    · split
      · intro x hx
        rcases List.mem_append.mp hx with mem|new
        · exact old.2 _ (from_trim mem)
        · obtain rfl := List.mem_singleton.mp new
          exact (Nat.ne_of_lt (holds_bound old.1)).symm
      · exact old.2
  | detached => exact old.2
  | touch | kernel => exact separated old.2 (fun _ => rfl)
  | start =>
    simp only [step,beginWork]
    split
    · exact old.2
    · exact separated old.2 (fun _ => rfl)
  | finish =>
    simp only [step,publish]
    split
    · exact old.2
    · exact separated old.2 (fun _ => rfl)
  | reap => exact fun y hy => old.2 y (List.mem_filter.mp hy).1
  | clear => simp [step]

theorem permanent (old : Gone s t) (events : List Event) : Gone (run s events) t := by
  induction events generalizing s with
  | nil => exact old
  | cons ev es ih => exact ih (stays_out old ev)

theorem no_revival (old : Gone s t) (events : List Event) :
    prepared (run s events) t.id = none := by
  have none : resident (run s events) t.id = none := by
    apply List.find?_eq_none.mpr
    intro x hx hit
    exact (permanent old events).2 x hx (of_decide_eq_true hit)
  simp [prepared,none]

theorem no_update (miss : ∀ e ∈ xs, pred e ≠ true) :
    adjust pred f move xs = xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [adjust,ite_eq_right (miss x List.mem_cons_self)]
    rw [ih (fun y hy => miss y (List.mem_cons_of_mem _ hy))]

theorem stale (old : Gone s t) (pending : s.pending = some t) (ok : Bool) :
    publish s ok = {s with pending := none} := by
  have miss : ∀ e ∈ s.live, byId t.id e ≠ true :=
    fun e he hit => old.2 e he (of_decide_eq_true hit)
  simp only [publish,pending,no_update miss]

theorem isolated (valid : Sound s) (k : Key) (events : List Event) :
    prepared (run (detach s k) events) (fresh s k).id = none := by
  apply no_revival
  exact ⟨issued _ _,fun e he => Nat.ne_of_lt (holds_bound (valid.entries e he).1)⟩

theorem found (hit : present s k = some t) : t.key = k ∧ ∃ x ∈ s.live, x.owner = t := by
  obtain ⟨x,hx,rfl⟩ := Option.map_eq_some_iff.mp hit
  have same := List.find?_some hx
  exact ⟨of_decide_eq_true same,x,List.mem_of_find?_eq_some hx,rfl⟩

theorem acquired (ok : Sound s) (k : Key) (cost now : Nat) :
    Holds (load s k cost now).history (acquire s k) ∧ (acquire s k).key = k := by
  unfold acquire load
  cases hit : present s k with
  | none =>
    simp only [Option.isSome_none,Bool.false_eq_true,ite_false,Option.getD_none]
    split <;> exact ⟨issued _ _,rfl⟩
  | some t =>
    obtain ⟨eq,x,hx,rfl⟩ := found hit
    exact ⟨(ok.entries x hx).1,eq⟩

theorem owner (ok : Sound s) (held : Holds s.history t) : resolve s t = t := by
  unfold resolve
  cases hit : prepared s t.id with
  | none => rfl
  | some u =>
    obtain ⟨x,hx,ready⟩ := Option.bind_eq_some_iff.mp hit
    have ent := ok.entries x (List.mem_of_find?_eq_some hx)
    have same := List.find?_some hx
    exact (ent.2.2 u ready).trans (ticket_eq ent.1 held (of_decide_eq_true same))

theorem interference (ok : Sound s) (held : Holds s.history t) (events : List Event) :
    resolve (run s events) t = t :=
  owner (trace ok events) (retained s events t held)

theorem after_load (ok : Sound s) (k : Key) (cost now : Nat) (events : List Event) :
    (resolve (run (load s k cost now) events) (acquire s k)).key = k := by
  have m := acquired ok k cost now
  rw [interference (sound_load ok _ _ _) m.1]
  exact m.2

theorem exact_ttl (e : Entry) (now : Nat) :
    recent now e = Daemon.keep ((now - e.last) / 1000000000) 0 := by
  unfold recent Daemon.keep ttl
  apply Bool.eq_iff_iff.mpr
  simp only [Nat.sub_zero,decide_eq_true_eq]
  omega

theorem live_at (s : State) (e : Entry) (now : Nat) :
    e ∈ (prune s now).live ↔ e ∈ s.live ∧ now < e.last + ttl := by
  simp only [prune,List.mem_filter,recent,decide_eq_true_eq]
  exact and_congr Iff.rfl (by unfold ttl; omega)

theorem expires (held : Holds s.history t)
    (all : ∀ x ∈ s.live, x.owner.id = t.id → x.last + ttl ≤ now) :
    Gone (prune s now) t := by
  refine ⟨held,?_⟩
  intro y hy same
  obtain ⟨before,time⟩ := (live_at _ _ _).mp hy
  exact Nat.not_lt_of_ge (all y before same) time

def projection (e : Entry) : Daemon.Entry Nat (Option Key) :=
  ⟨e.owner.id,some (e.ready.getD e.owner).key,e.last⟩

theorem projected (ok : Sound s) :
    Daemon.Valid (fun id => s.history[id]?) (s.live.map projection) := by
  intro item mem
  obtain ⟨x,hx,rfl⟩ := List.mem_map.mp mem
  have own := ok.entries x hx
  change some (x.ready.getD x.owner).key = s.history[x.owner.id]?
  rw [own.1]
  cases ready : x.ready with
  | none => rfl
  | some a => rw [own.2.2 a ready]; rfl

theorem shared_lookup (ok : Sound s) (held : Holds s.history t) (events : List Event) :
    let z := run s events
    Daemon.reuse (fun id => z.history[id]?) t.id (z.live.map projection) = some t.key := by
  simp only
  rw [Daemon.exact (projected (trace ok events))]
  exact retained s events t held

end Promotion
