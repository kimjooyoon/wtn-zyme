import Resident

namespace Promotion

def number (e : Entry) := e.owner.id
def identityKey (e : Entry) := e.owner.key

structure Bounded (es : List Entry) : Prop where
  count : es.length ≤ limit
  memory : weight es ≤ capacity
  ids : (es.map number).Nodup
  keys : (es.map identityKey).Nodup

variable {s : State} {xs ys : List Entry} {cost : Nat} {k : Key}
  {f : Entry → Entry} {pred : Entry → Bool} {move : Bool}

theorem room (small : cost ≤ capacity) (es : List Entry) :
    (trim cost es).length < limit ∧ weight (trim cost es) + cost ≤ capacity := by
  induction es with
  | nil => exact ⟨by change 0 < limit; decide,by simpa [trim,weight]⟩
  | cons e es ih =>
    rw [trim]
    split
    · assumption
    · exact ih

theorem kept (cost : Nat) (es : List Entry) : (trim cost es).Sublist es := by
  induction es with
  | nil => exact .refl _
  | cons e es ih =>
    rw [trim]
    split
    · exact .refl _
    · exact ih.cons _

theorem less (sub : xs.Sublist ys) : weight xs ≤ weight ys := by
  induction sub with
  | slnil => exact Nat.le_refl _
  | cons _ _ ih | cons_cons _ _ ih =>
    simp only [weight,List.map_cons,List.sum_cons] at ih ⊢
    omega

theorem reduced (ok : Bounded ys) (sub : xs.Sublist ys) : Bounded xs :=
  ⟨Nat.le_trans sub.length_le ok.count,Nat.le_trans (less sub) ok.memory,
    (sub.map _).nodup ok.ids,(sub.map _).nodup ok.keys⟩

theorem reordered (g : Entry → α) (same : ∀ e, g (f e) = g e) :
    ((adjust pred f move xs).map g).Perm (xs.map g) := by
  induction xs with
  | nil => exact .refl _
  | cons x xs ih =>
    rw [adjust]
    split
    · cases move
      · simp [same]
      · simp only [ite_true,List.map_append,List.map_cons,List.map_nil,same]
        exact List.perm_append_comm
    · exact ih.cons _

theorem unchanged (same : ∀ e, (f e).cost = e.cost) :
    weight (adjust pred f move xs) = weight xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [adjust]
    split
    · cases move <;> simp [weight,same,Nat.add_comm]
    · simp only [weight,List.map_cons,List.sum_cons] at ih ⊢
      rw [ih]

theorem rearranged (ok : Bounded xs) (owner : ∀ e, (f e).owner = e.owner)
    (same : ∀ e, (f e).cost = e.cost) : Bounded (adjust pred f move xs) := by
  have ids := reordered (xs := xs) (pred := pred) (move := move) (f := f) number
    (fun x => by simp only [number,owner])
  have keys := reordered (xs := xs) (pred := pred) (move := move) (f := f) identityKey
    (fun x => by simp only [identityKey,owner])
  have size := ids.length_eq
  simp only [List.length_map] at size
  exact ⟨size.symm ▸ ok.count,by rw [unchanged same]; exact ok.memory,
    ids.nodup_iff.mpr ok.ids,keys.nodup_iff.mpr ok.keys⟩

theorem add_one (ok : Bounded xs) (e : Entry)
    (fits : xs.length < limit ∧ weight xs + e.cost ≤ capacity)
    (id : ∀ y ∈ xs, number y ≠ number e)
    (key : ∀ y ∈ xs, identityKey y ≠ identityKey e) : Bounded (xs ++ [e]) := by
  have extend {α : Type} (g : Entry → α) (nd : (xs.map g).Nodup) (fresh : ∀ y ∈ xs, g y ≠ g e) :
      ((xs ++ [e]).map g).Nodup := by
    rw [List.map_append,List.map_singleton]
    refine List.nodup_append.mpr ⟨nd,by simp,?_⟩
    intro a ha b hb
    obtain ⟨x,hx,rfl⟩ := List.mem_map.mp ha
    obtain rfl := List.mem_singleton.mp hb
    exact fresh x hx
  refine ⟨by rw [List.length_append]; exact fits.1,?_,extend _ ok.ids id,extend _ ok.keys key⟩
  simpa [weight] using fits.2

theorem change_fits (h : Sound s) (ok : Bounded s.live) (k : Key) (cost now : Nat) :
    Bounded (load s k cost now).live := by
  unfold load
  split
  · exact rearranged ok (fun _ => rfl) (fun _ => rfl)
  · rename_i absent
    have unavailable : s.live.find? (byKey k) = none := by
      simpa [present] using absent
    split
    · rename_i small
      refine add_one (reduced ok (kept _ _)) _ (room small _) ?_ ?_
      · intro e mem
        exact Nat.ne_of_lt (holds_bound (h.entries e (from_trim mem)).1)
      · intro e mem
        exact fun same => List.find?_eq_none.mp unavailable e (from_trim mem)
          (decide_eq_true same)
    · exact ok

theorem bounded_step (h : Sound s) (ok : Bounded s.live) (ev : Event) :
    Bounded (step s ev).live := by
  cases ev with
  | build => exact change_fits h ok _ _ _
  | detached => exact ok
  | touch | kernel => exact rearranged ok (fun _ => rfl) (fun _ => rfl)
  | start =>
    simp only [step,beginWork]
    split
    · exact ok
    · exact rearranged ok (fun _ => rfl) (fun _ => rfl)
  | finish =>
    simp only [step,publish]
    split
    · exact ok
    · exact rearranged ok (fun _ => rfl) (fun _ => rfl)
  | reap => exact reduced ok List.filter_sublist
  | clear => change Bounded []; exact ⟨by decide,by decide,by simp,by simp⟩

theorem bounded_run (h : Sound s) (ok : Bounded s.live) (events : List Event) :
    Bounded (run s events).live := by
  induction events generalizing s with
  | nil => exact ok
  | cons ev es ih => exact ih (invariant h ev) (bounded_step h ok ev)

theorem bounded (events : List Event) : Bounded (run {} events).live :=
  bounded_run empty ⟨by decide,by decide,by simp,by simp⟩ events

end Promotion
