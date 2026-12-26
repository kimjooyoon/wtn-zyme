import Bridge
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace Snapshot

open Zyme

def attach (prior : List Label) (n : Source) : List Label :=
  let next : Label := match n with
    | .balance => (2,16,1,1,0,[0])
    | .expr x =>
      let (k,op,t,_,imm,refs) := label x
      let affected := refs.any fun i =>
        match prior[i]? with
        | some (_,_,_,1,_,_) => true
        | _ => false
      (k,op,t,affected.toNat,imm,refs.map Nat.succ)
  prior ++ [next]

structure Sample where
  src : List Nat
  code : Rows
  roots : Rows
  nodes : List Label
  sinks : List Nat

def certify (q : Sample) : Bool :=
  accepted q.src q.code q.roots &&
  decide (q.nodes = quote.foldl attach []) &&
  decide (q.sinks = List.range' (q.code.length + 1) q.roots.length) &&
  decide ((q.code.filter (· == [16,0,0])).length = 1) &&
  decide (arity lowered = 4 ∧ used lowered = true)

def Meaning (q : Sample) : Prop :=
  q.nodes = quote.foldl attach [] ∧
  q.sinks = List.range' (q.code.length + 1) q.roots.length ∧
  (q.code.filter (· == [16,0,0])).length = 1 ∧
  arity lowered = 4 ∧ used lowered = true ∧
  parsePlan (q.code.map (rewriteReg 3)) q.roots = some lowered ∧
  ∀ ρ has, run ρ has q.src = packed ρ has q.code q.roots ∧
    includePrice (ρ 0) (ρ 1) (packed ρ has q.code q.roots) =
      Grouped.spend ((ρ 0).toNat,(ρ 1).toNat) (ρ 2).toNat has.toNat

theorem sound {q : Sample} (h : certify q = true) : Meaning q := by
  simp only [certify,Bool.and_eq_true,decide_eq_true_eq,and_assoc] at h
  obtain ⟨valid,g,s,r,a,u⟩ := h
  refine ⟨g,s,r,a,u,?_,snapshot_exact valid⟩
  simp only [accepted,Bool.and_eq_true,decide_eq_true_eq] at valid
  exact parse_project valid.2.2 3

theorem stale {q : Sample} (valid : Meaning q) (ρ : Inputs) {current saved : UInt64}
    (different : current ≠ saved) (fits : (ρ 0).toNat + (ρ 1).toNat < Grouped.limit)
    (hc : (ρ 2).toNat ≤ current.toNat) (hs : (ρ 2).toNat ≤ saved.toNat) :
    run ρ current q.src ≠ packed ρ saved q.code q.roots := by
  obtain ⟨_,_,_,_,_,_,sem⟩ := valid
  intro eq
  have wrong := (sem ρ current).1.symm.trans eq
  have same := (sem ρ current).2.symm.trans
    ((congrArg (includePrice (ρ 0) (ρ 1)) wrong).trans (sem ρ saved).2)
  simp only [Grouped.spend,fits,hc,hs,and_self,ite_true,Option.some.injEq,List.cons.injEq] at same
  exact different (UInt64.toNat_inj.mp same.2.2.1)

theorem offer_live {q : Sample} (valid : Meaning q) {s : Book.State} {who id cost stake : Nat}
    (offer : Book.allowed s ⟨5,who,id,cost⟩ = true)
    (amount : cost + stake < Grouped.limit)
    (funds : (s.balance who).total < Grouped.limit) :
    let p := s.balance who
    let t := Book.after s ⟨5,who,id,cost⟩
    let d := (t.claim id).reward
    let c := UInt64.ofNat cost
    let k := UInt64.ofNat stake
    let ρ := inject c k (UInt64.ofNat p.earned)
    includePrice c k (run ρ (UInt64.ofNat p.total) q.src) =
      some [cost,stake,p.total,cost + stake - p.total,1,d.free,d.earned] ∧
    Book.plus (t.balance who) d = p := by
  obtain ⟨_,_,_,_,_,plan,sem⟩ := valid
  dsimp only
  rw [(sem _ _).1,packed,plan]
  exact offer_quote offer amount funds

structure Observation where
  cost : UInt64
  stake : UInt64
  earned : UInt64
  has : UInt64
  reply : Option (List Nat)

def matchesRow (x : Observation) :=
  decide (Grouped.spend (x.cost.toNat,x.stake.toNat) x.earned.toNat x.has.toNat =
    x.reply.map (fun xs => x.cost.toNat :: x.stake.toNat :: xs))

def Responds (q : Sample) (x : Observation) : Prop :=
  let ρ := inject x.cost x.stake x.earned
  words (run ρ x.has q.src) = x.reply ∧ words (packed ρ x.has q.code q.roots) = x.reply

theorem observed {q : Sample} {xs : List Observation} (h : Meaning q)
    (ok : xs.all matchesRow = true) : ∀ x ∈ xs, Responds q x := by
  intro x hx
  obtain ⟨_,_,_,_,_,_,sem⟩ := h
  obtain ⟨same,spec⟩ := sem (inject x.cost x.stake x.earned) x.has
  have checked := of_decide_eq_true (List.all_eq_true.mp ok x hx)
  let r := packed (inject x.cost x.stake x.earned) x.has q.code q.roots
  have reply : words r = x.reply := by
    have eq : includePrice x.cost x.stake r =
        x.reply.map (fun ys => x.cost.toNat :: x.stake.toNat :: ys) := spec.trans checked
    unfold includePrice at eq
    have stripEq := congrArg (fun a => a.map (List.drop 2)) eq
    simpa [Option.map_map,Function.comp_def] using stripEq
  unfold Responds
  dsimp only
  rw [same]
  exact ⟨reply,reply⟩

open Lean

def inspectProofs (names : List Name) : Elab.Command.CommandElabM Unit := do
  for n in names do
    unless (← getEnv).find? n |>.any (·.isTheorem) do throwError "{n}"
    for ax in ← Lean.collectAxioms n do
      unless [``propext,``Classical.choice,``Quot.sound].contains ax do throwError "{n} {ax}"

run_cmd inspectProofs [``single,``replace,``substitution,``parse_reg,``parse_code,``parse_project,``capture,
  ``free_slot,``strip,``stack_graph,``read_slot,``compiled,``concrete_quote,``no_sum,``no_free,``complete,
  ``bounded_min,``shortfall,``full_quote,``spend_exact,``snapshot_exact,``priced_exact,``grouped,
  ``offer_quote,``partial_cover,``sound,``stale,``offer_live,``observed]

end Snapshot
