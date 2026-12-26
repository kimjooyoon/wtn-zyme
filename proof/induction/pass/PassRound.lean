import PassRestore

namespace PassGraph

open Zyme Adaptive

def materialize (q : Packet) (code roots : Rows) : Packet :=
  let graph := (parsePlan code roots).getD []
  ⟨q.job,q.src,arity graph,code,roots,graph.map label,List.range' code.length roots.length⟩

def expand (q : Packet) (p : Packed) : Packet :=
  materialize q (words (widen p)) (links (widen p))

variable {q h : Packet} {r : Layout} {p : Packed}

theorem reject_forward (m : Matches q.code q.roots r) (bad : r.k ≤ r.arg) :
    check q = none := by
  cases ok : check q with
  | none => rfl
  | some x => exact False.elim ((Nat.not_lt.mpr bad) (topo ok m))

theorem relabel (valid : check q = some ()) : materialize q q.code q.roots = q := by
  obtain ⟨_,_,ns,_,_,parsed,_,_,_,range,graph,sinks,_⟩ := check_sound _ valid
  simp only [materialize,parsed,Option.getD_some,range,← graph,← sinks]

theorem compress (valid : check q = some ()) (m : Matches q.code q.roots r) :
    pack q = some (narrow r) ∧ expand q (narrow r) = q := by
  obtain ⟨hot,lookup⟩ := selected m
  constructor
  · simp only [pack,hot,ite_true,lookup,Option.map_some]
  · rw [expand,byte_exact valid m,rebuilt m,← m.ids,relabel valid]

theorem round_trip (valid : check q = some ()) (hot : Direct.pattern q.code q.roots = true) :
    ∃ p, pack q = some p ∧ expand q p = q ∧
      (slots (widen p)).Nodup ∧ (widen p).arg < (widen p).k ∧
      ∀ i < 5, i ∈ slots (widen p) := by
  obtain ⟨r,m⟩ := matched hot
  obtain ⟨packed,eq⟩ := compress valid m
  refine ⟨_,packed,eq,?_⟩
  rw [byte_exact valid m]
  exact ⟨distinct m,topo valid m,fun _ hi => cover m hi⟩

theorem recovered (valid : check q = some ()) (picked : pack q = some p) :
    expand q p = q ∧ Direct.pattern q.code q.roots = true := by
  cases hot : Direct.pattern q.code q.roots with
  | false => simp [pack,hot] at picked
  | true =>
    obtain ⟨x,chosen,equal,_⟩ := round_trip valid hot
    rw [picked] at chosen
    cases chosen
    exact ⟨equal,rfl⟩

theorem injective (valid : check q = some ()) (other : check h = some ())
    (a : pack q = some p) (b : pack h = some p) :
    q.code = h.code ∧ q.roots = h.roots ∧ q.graph = h.graph ∧
      q.sinks = h.sinks ∧ q.arity = h.arity := by
  rw [← (recovered valid a).1,← (recovered other b).1]
  exact ⟨rfl,rfl,rfl,rfl,rfl⟩

theorem join (valid : check q = some ()) (picked : pack q = some p) :
    job q = Direct.forward ∧ invoke q = Direct.forward ∧ meaning (expand q p) = Direct.forward := by
  obtain ⟨same,hot⟩ := recovered valid picked
  have sound := check_sound _ valid
  rw [same,job_meaning sound,implementation sound,Direct.meaning_eq valid hot]
  exact ⟨rfl,rfl,rfl⟩

theorem transfer {D T : Type} {R : D → T → Prop} {allowed : Book.Event → Prop}
    {base : Engine D} {fast : Engine T} {mask view : Nat} {sink : Scan.Sink}
    {d : D} {t : T} {xs : List Scan.Input} (valid : check q = some ())
    (picked : pack q = some p) (nonzero : mask ≠ 0)
    (sim : Simulates R allowed base fast) (scope : Scan.Scope mask allowed)
    (rel : R d t) (safe : ∀ i ∈ xs, Scan.Fits i) (width : Nat) :
    Scan.Agreement (expand q p) base d mask view sink xs
      (Scan.scan fast width mask view sink t xs) := by
  obtain ⟨same,hot⟩ := recovered valid picked
  rw [same]
  have detects : Direct.detects q 4 [] mask = true := decide_eq_true ⟨rfl,rfl,nonzero,hot⟩
  exact Scan.compiled valid detects sim scope rel safe width

end PassGraph
