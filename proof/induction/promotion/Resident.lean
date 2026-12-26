import Std

namespace Promotion

inductive Kind where
  | source | graph | image | inferred
  deriving DecidableEq

structure Key where
  kind : Kind
  bytes : List UInt8
  deriving DecidableEq

structure Ticket where
  id : Nat
  key : Key
  deriving DecidableEq

structure Entry where
  owner : Ticket
  last : Nat
  cost : Nat
  calls : Nat := 0
  ready : Option Ticket := none
  deriving DecidableEq

structure State where
  history : List Key := []
  live : List Entry := []
  pending : Option Ticket := none
  deriving DecidableEq

def limit := 16
def capacity := 1048576
def ttl := 3600 * 1000000000

def weight (xs : List Entry) := (xs.map Entry.cost).sum

def trim (cost : Nat) : List Entry → List Entry
  | [] => []
  | e :: es =>
    if (e::es).length < limit ∧ weight (e::es) + cost ≤ capacity then e::es
    else trim cost es

def adjust (pred : Entry → Bool) (f : Entry → Entry) (move : Bool) :
    List Entry → List Entry
  | [] => []
  | e :: es => if pred e then
      if move then es ++ [f e] else f e :: es
    else e :: adjust pred f move es

def byKey (k : Key) (e : Entry) := decide (e.owner.key = k)
def byId (i : Nat) (e : Entry) := decide (e.owner.id = i)
def hot (e : Entry) := decide (e.calls = 2)
def present (s : State) (k : Key) := (s.live.find? (byKey k)).map Entry.owner
def resident (s : State) (i : Nat) := s.live.find? (byId i)
def prepared (s : State) (i : Nat) := (resident s i).bind Entry.ready
def resolve (s : State) (t : Ticket) := (prepared s t.id).getD t

def fresh (s : State) (k : Key) : Ticket := ⟨s.history.length,k⟩
def acquire (s : State) (k : Key) := (present s k).getD (fresh s k)
def detach (s : State) (k : Key) := {s with history := s.history ++ [k]}

def access (now : Nat) (request : Bool) (e : Entry) : Entry :=
  {e with last := now, calls := if request && e.ready.isNone && e.calls < 2 then e.calls+1 else e.calls}

def load (s : State) (k : Key) (cost now : Nat) : State :=
  if (present s k).isSome then
    {s with live := adjust (byKey k) (access now false) true s.live}
  else if cost ≤ capacity then
    {detach s k with live := trim cost s.live ++ [⟨fresh s k, now, cost, 0, none⟩]}
  else detach s k

def beginWork (s : State) : State :=
  match s.pending with
  | some _ => s
  | none =>
    {s with pending := (s.live.find? hot).map Entry.owner
            live := adjust hot (fun e => {e with calls := 3}) false s.live}

def publish (s : State) (success : Bool) : State :=
  match s.pending with
  | none => s
  | some t =>
    {s with pending := none
            live := adjust (byId t.id) (fun e => {e with ready := if success then some t else none})
              false s.live}

def recent (now : Nat) (e : Entry) := decide (now - e.last < ttl)
def prune (s : State) (now : Nat) := {s with live := s.live.filter (recent now)}

inductive Event where
  | build (k : Key) (cost now : Nat)
  | detached (k : Key)
  | touch (id now : Nat)
  | kernel (id now : Nat)
  | start
  | finish (success : Bool)
  | reap (now : Nat)
  | clear
  deriving DecidableEq

def step (s : State) : Event → State
  | .build k cost now => load s k cost now
  | .detached k => detach s k
  | .touch i now => {s with live := adjust (byId i) (access now false) true s.live}
  | .kernel i now => {s with live := adjust (byId i) (access now true) true s.live}
  | .start => beginWork s
  | .finish ok => publish s ok
  | .reap now => prune s now
  | .clear => {s with live := []}

def run (s : State) (events : List Event) := events.foldl step s

def Holds (h : List Key) (t : Ticket) := h[t.id]? = some t.key
def Extends (h h' : List Key) := ∀ t, Holds h t → Holds h' t
def Owns (h : List Key) (e : Entry) :=
  Holds h e.owner ∧ e.calls ≤ 3 ∧ ∀ t, e.ready = some t → t = e.owner

structure Sound (s : State) : Prop where
  entries : ∀ e ∈ s.live, Owns s.history e
  worker : ∀ t, s.pending = some t → Holds s.history t

variable {s : State} {h g : List Key} {k : Key} {i cost now : Nat} {a b : Ticket}
  {e : Entry} {es : List Entry}

theorem holds_bound (ha : Holds h a) : a.id < h.length :=
  (List.getElem?_eq_some_iff.mp ha).choose

theorem ticket_eq (ha : Holds h a) (hb : Holds h b) (same : a.id = b.id) : a = b := by
  unfold Holds at ha hb
  rw [same,hb] at ha
  cases a
  cases b
  simp_all

theorem append_extends (h : List Key) (k : Key) : Extends h (h ++ [k]) := by
  intro t ht
  unfold Holds
  rw [List.getElem?_append_left (holds_bound ht)]
  exact ht

theorem issued (s : State) (k : Key) : Holds (detach s k).history (fresh s k) :=
  List.getElem?_concat_length

theorem preserve_origin (s : State) (event : Event) : Extends s.history (step s event).history := by
  have id : Extends s.history s.history := fun _ ht => ht
  cases event with
  | build k cost now =>
    simp only [step,load]
    split
    · exact id
    · split <;> exact append_extends _ _
  | detached => exact append_extends _ _
  | start => cases eq : s.pending <;> simpa only [step,beginWork,eq] using id
  | finish => cases eq : s.pending <;> simpa only [step,publish,eq] using id
  | _ => exact id

theorem retained (s : State) (events : List Event) : Extends s.history (run s events).history := by
  induction events generalizing s with
  | nil => exact fun _ ht => ht
  | cons event es ih => exact fun t ht => ih (step s event) t (preserve_origin s event t ht)

theorem from_trim (mem : e ∈ trim cost es) : e ∈ es := by
  induction es with
  | nil => exact mem
  | cons x xs ih =>
    rw [trim] at mem
    split at mem
    · exact mem
    · exact List.mem_cons_of_mem _ (ih mem)

theorem from_adjust {f : Entry → Entry} {pred : Entry → Bool} {move : Bool}
    (mem : e ∈ adjust pred f move es) :
    e ∈ es ∨ ∃ x ∈ es, pred x = true ∧ e = f x := by
  induction es with
  | nil => exact .inl mem
  | cons x xs ih =>
    rw [adjust] at mem
    split at mem
    · rename_i hit
      have either : e ∈ xs ∨ e = f x := by
        cases move <;> simp_all [or_comm]
      rcases either with old|modified
      · exact .inl (List.mem_cons_of_mem _ old)
      · exact .inr ⟨x,List.mem_cons_self,hit,modified⟩
    · rcases List.mem_cons.mp mem with rfl|tail
      · exact .inl List.mem_cons_self
      rcases ih tail with old|⟨u,hu,ok,eq⟩
      · exact .inl (List.mem_cons_of_mem _ old)
      · exact .inr ⟨u,List.mem_cons_of_mem _ hu,ok,eq⟩

theorem adjust_owns {f : Entry → Entry} {pred : Entry → Bool} {move : Bool}
    (valid : Sound s) (ok : ∀ x ∈ s.live, pred x = true → Owns s.history (f x)) :
    ∀ x ∈ adjust pred f move s.live, Owns s.history x := by
  intro x hx
  rcases from_adjust hx with orig | ⟨y,hy,hit,rfl⟩
  · exact valid.entries _ orig
  · exact ok _ hy hit

theorem access_owns (h : Owns g e) (now : Nat) (req : Bool) : Owns g (access now req e) := by
  refine ⟨h.1,?_,h.2.2⟩
  have he := h.2.1
  simp only [access,Bool.and_eq_true,decide_eq_true_eq]
  split <;> omega

theorem detached (ok : Sound s) (k : Key) : Sound (detach s k) := by
  have keep := append_extends s.history k
  refine ⟨fun x hx => ?_,fun t ht => keep t (ok.worker t ht)⟩
  obtain ⟨old,data⟩ := ok.entries x hx
  exact ⟨keep _ old,data⟩

theorem sound_load (ok : Sound s) (k : Key) (cost now : Nat) : Sound (load s k cost now) := by
  unfold load
  split
  · exact ⟨adjust_owns ok (fun x hx _ => access_owns (ok.entries x hx) now false),ok.worker⟩
  · split
    · refine ⟨?_,(detached ok k).worker⟩
      intro x hx
      rcases List.mem_append.mp hx with old | single
      · exact (detached ok k).entries x (from_trim old)
      · obtain rfl := List.mem_singleton.mp single
        exact ⟨issued s k,Nat.zero_le _,by simp⟩
    · exact detached ok k

theorem sound_start (ok : Sound s) : Sound (beginWork s) := by
  unfold beginWork
  split
  · exact ok
  · refine ⟨adjust_owns ok (fun x hx _ =>
        ⟨(ok.entries x hx).1,Nat.le_refl _,(ok.entries x hx).2.2⟩),?_⟩
    intro t job
    obtain ⟨x,hx,rfl⟩ := Option.map_eq_some_iff.mp job
    exact (ok.entries x (List.mem_of_find?_eq_some hx)).1

theorem sound_publish (ok : Sound s) (success : Bool) : Sound (publish s success) := by
  unfold publish
  split
  · exact ok
  · rename_i t job
    refine ⟨adjust_owns ok ?_,by simp⟩
    intro x hx hit
    have valid := ok.entries x hx
    have same := ticket_eq valid.1 (ok.worker t job) (of_decide_eq_true hit)
    refine ⟨valid.1,valid.2.1,?_⟩
    cases success <;> simp [same]

theorem invariant (ok : Sound s) (event : Event) : Sound (step s event) := by
  cases event with
  | build => exact sound_load ok _ _ _
  | detached => exact detached ok _
  | touch => exact ⟨adjust_owns ok (fun x hx _ => access_owns (ok.entries x hx) _ false),ok.worker⟩
  | kernel => exact ⟨adjust_owns ok (fun x hx _ => access_owns (ok.entries x hx) _ true),ok.worker⟩
  | start => exact sound_start ok
  | finish => exact sound_publish ok _
  | reap => exact ⟨fun e he => ok.entries e (List.mem_filter.mp he).1,ok.worker⟩
  | clear => exact ⟨by simp [step],ok.worker⟩

theorem trace (ok : Sound s) (events : List Event) : Sound (run s events) := by
  induction events generalizing s with
  | nil => exact ok
  | cons e es ih => exact ih (invariant ok e)

theorem empty : Sound {} := by constructor <;> simp

end Promotion
