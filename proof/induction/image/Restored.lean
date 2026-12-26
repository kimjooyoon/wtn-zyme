import Capsule
import Verified

namespace Portable
open Refine

def linked (p : Zyme.Packet) (g : Graph) : Bool :=
  valid g && decide (Zyme.check p = some () ∧ Zyme.parsePlan p.code p.roots = some g.nodes ∧
    ty p = some g.ty)

def Graph.stage (g : Graph) : Stage :=
  ⟨⟨Zyme.arity g.nodes,g.ty,fun xs => answer (g.eval (inputs xs))⟩,[]⟩

structure Linked (p : Zyme.Packet) (g : Graph) : Prop where
  checked : valid g = true
  preserves : Zyme.Preserves p
  nodes : p.graph = g.nodes.map Zyme.label
  arity : p.arity = Zyme.arity g.nodes
  single : ty p = some g.ty
  source : job p = g.eval
  stack : Zyme.invoke p = g.eval
  plan : Zyme.meaning p = g.eval

theorem link {p : Zyme.Packet} {g : Graph} (ok : linked p g = true) : Linked p g := by
  simp only [linked,Bool.and_eq_true,decide_eq_true_eq] at ok
  obtain ⟨good,yes,plan,tag⟩ := ok
  have spec := Zyme.check_sound p yes
  have eq : Zyme.meaning p = g.eval := by
    funext ρ
    simp [Zyme.meaning,plan,Graph.eval]
  have stack := (Zyme.implementation spec).trans eq
  refine ⟨good,spec,?_,?_,tag,?_,stack,eq⟩
  all_goals
    obtain ⟨j,_,q,parse,_,raw,_,_,_,width,label,_,agree⟩ := spec
    rw [plan] at raw
    cases raw
  · exact label
  · exact width.symm
  · funext ρ
    simp only [job,parse,Graph.eval]
    exact (agree ρ).2

theorem transported {p : Zyme.Packet} {g h : Graph} {d : Digest}
    (ok : Linked p g) (loaded : restore d (image d g) = some h) :
    Linked p h ∧ p.graph = h.nodes.map Zyme.label ∧
    ∀ ρ, job p ρ = h.eval ρ ∧ Zyme.invoke p ρ = h.eval ρ := by
  rw [round_trip d ok.checked] at loaded
  cases loaded
  exact ⟨ok,ok.nodes,fun ρ => ⟨congrFun ok.source ρ,congrFun ok.stack ρ⟩⟩

theorem model_eq {p : Zyme.Packet} {g : Graph} (ok : Linked p g) :
    model p (Zyme.meaning p) = g.stage.model := by
  unfold model Graph.stage
  rw [ok.arity,ok.single,ok.plan]
  rfl

def erase : Report → Report
  | .miss i got _ => .miss i got none
  | r => r

theorem inspect_erased (m : Model) (history : Tests) (i : Nat) (x : Example) :
    inspect m [] i x = (inspect m history i x).map erase := by
  unfold inspect
  split
  · rfl
  split
  · rfl
  dsimp only
  split <;> rfl

theorem scan_erased (m : Model) (history xs : Tests) (i : Nat) :
    scan m [] i xs = erase (scan m history i xs) := by
  induction xs generalizing i with
  | nil => rfl
  | cons x xs ih =>
    rw [scan,scan,inspect_erased m history]
    cases inspect m history i x with
    | none => exact ih (i+1)
    | some => rfl

theorem check_erased (m : Model) (history xs : Tests) :
    check m [] xs = erase (check m history xs) := by
  unfold check
  split
  · rfl
  split
  · rfl
  exact scan_erased _ _ _ _

theorem feedback {p : Zyme.Packet} {g : Graph} (ok : Linked p g) (h xs : Tests) :
    review g.stage xs = erase (review (stage p h) xs) := by
  change check g.stage.model [] xs = erase (check (model p (Zyme.meaning p)) h xs)
  rw [model_eq ok,check_erased _ h]

theorem no_history {p : Zyme.Packet} {g : Graph} {h xs : Tests} {i : Nat}
    {got : Option Answer} {next : Tests} (ok : Linked p g)
    (bad : review (stage p h) xs = .miss i got (some next)) :
    review g.stage xs = .miss i got none ∧ review g.stage xs ≠ review (stage p h) xs := by
  rw [feedback ok h,bad]
  exact ⟨rfl,by simp [erase]⟩

theorem retained {p : Zyme.Packet} {g : Graph} {h : Tests}
    (ok : Linked p g) (learned : Verified p h) :
    Agrees g.stage.model h ∧ g.stage.history = [] := by
  rw [← model_eq ok]
  exact ⟨learned.ready.2.2.2.2,rfl⟩

theorem success_shape {g : Graph} {ρ : Zyme.Inputs} {ys : List (Zyme.Ty × UInt64)}
    (ok : g.eval ρ = some ys) : ∃ x, ys = [(g.ty,x)] := by
  have rows (rs : List Cell) (s t : Zyme.State UInt64)
      (pass : (rs.map Cell.node).foldlM (Zyme.node (Zyme.strict ρ)) s = some t) :
      t.outputs = s.outputs := by
    induction rs generalizing s with
    | nil => cases pass; rfl
    | cons r rs ih =>
      rw [List.map_cons,List.foldlM_cons] at pass
      obtain ⟨v,first,rest⟩ := Option.bind_eq_some_iff.mp pass
      rw [ih v rest]
      cases r with
      | lit | arg => cases first; rfl
      | bin =>
        simp only [Cell.node,Zyme.node,Zyme.binary,Option.bind_eq_bind,Option.bind_eq_some_iff] at first
        obtain ⟨_,_,_,_,more⟩ := first
        split at more
        · obtain ⟨_,_,eq⟩ := Option.bind_eq_some_iff.mp more
          cases eq
          rfl
        · contradiction
  unfold Graph.eval Graph.nodes Zyme.evalDag at ok
  rw [List.foldlM_append] at ok
  obtain ⟨v,hv,rfl⟩ := Option.map_eq_some_iff.mp ok
  obtain ⟨u,hu,last⟩ := Option.bind_eq_some_iff.mp hv
  have empty := rows _ _ _ hu
  simp only [List.foldlM_cons,List.foldlM_nil,Zyme.node,Zyme.output,Option.bind_eq_bind,
    Option.bind_eq_some_iff] at last
  obtain ⟨a,read,eq⟩ := last
  obtain ⟨⟨t,z⟩,_,out⟩ := read
  split at out
  · rename_i yes
    cases out
    cases eq
    exact ⟨z,by simp [empty,← yes]⟩
  · contradiction

end Portable
