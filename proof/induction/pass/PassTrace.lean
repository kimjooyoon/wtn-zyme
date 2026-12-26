import PassRound

namespace PassGraph

open Adaptive Book

structure Example where
  mask : Nat
  view : Nat
  input : List Scan.Input
  stop : Option Nat
  trace : Scan.Trace

namespace Example

def sink (x : Example) : Scan.Sink := fun entry =>
  if x.stop = some entry.index then some (91,53) else none

def creditOnly (x : Example) : Prop := x.mask = 4 ∨ x.mask = 8 ∨ x.mask = 12

instance (x : Example) : Decidable x.creditOnly := by unfold creditOnly; infer_instance

def observed (x : Example) :=
  if x.view % 2 = 0 then Scan.scan step 11 x.mask x.view x.sink {} x.input
  else if x.creditOnly then Scan.scan Direct.creditCell 8 x.mask x.view x.sink 0 x.input
  else Scan.scan (cacheEngine false) 8 x.mask x.view x.sink {} x.input

def checked (x : Example) :=
  decide (x.mask ≠ 0 ∧ x.mask < 256 ∧ x.view < 4 ∧
    (∀ i ∈ x.input, Scan.Fits i) ∧ x.observed = x.trace)

def agrees (x : Example) (q : Zyme.Packet) : Prop :=
  if x.view % 2 = 0 then
    Scan.Agreement q step {} x.mask x.view x.sink x.input x.trace ∧
    Scan.scan compact 11 x.mask x.view x.sink {} x.input = x.trace
  else
    Scan.Agreement q audited {} x.mask x.view x.sink x.input x.trace ∧
    (∀ shrink, Scan.scan (cacheEngine shrink) 8 x.mask x.view x.sink {} x.input = x.trace) ∧
    (x.creditOnly → Scan.scan Direct.creditCell 8 x.mask x.view x.sink 0 x.input = x.trace)

end Example

variable {q : Zyme.Packet} {x : Example} {p : Packed}

theorem agrees (cert : Zyme.check q = some ()) (pass : pack q = some p)
    (observed : x.checked = true) : x.agrees (expand q p) := by
  obtain ⟨eq,hot⟩ := recovered cert pass
  obtain ⟨nz,_,_,fits,reply⟩ := of_decide_eq_true observed
  have ready : Direct.detects q 4 [] x.mask = true := decide_eq_true ⟨rfl,rfl,nz,hot⟩
  rw [eq,Example.agrees]
  unfold Example.observed at reply
  split
  · rename_i even
    rw [ite_eq_left even] at reply
    exact Scan.receipt cert ready fits reply
  · rename_i odd
    rw [ite_eq_right odd] at reply
    split at reply
    · rename_i restricted
      obtain ⟨a,b,c⟩ := Scan.credits cert ready restricted fits reply
      exact ⟨a,b,fun _ => c⟩
    · rename_i mixed
      obtain ⟨a,b⟩ := Scan.mixed cert ready fits reply
      exact ⟨a,b,fun bad => False.elim (mixed bad)⟩

structure Capture where
  source : Zyme.Packet
  layout : Layout
  code : Zyme.Rows
  roots : Zyme.Rows

namespace Capture

def target (c : Capture) := materialize c.source c.code c.roots

def checked (c : Capture) :=
  decide (Zyme.check c.source = some () ∧
    Zyme.check c.target = some () ∧
    extract c.code c.roots = some c.layout ∧
    pack c.target = some (narrow c.layout))

end Capture

structure Certified (c : Capture) : Prop where
  source : Zyme.Preserves c.source
  valid : Zyme.Preserves c.target
  bytes : widen (narrow c.layout) = c.layout
  recovered : expand c.target (narrow c.layout) = c.target
  exactCode : words c.layout = c.code
  exactRoots : links c.layout = c.roots
  reference : job c.source = Direct.forward
  stack : Zyme.invoke c.source = Direct.forward
  dag : Zyme.meaning c.source = Direct.forward
  physical : Zyme.meaning (expand c.target (narrow c.layout)) = Direct.forward
  trace : ∀ x : Example, x.checked = true → x.agrees (expand c.target (narrow c.layout))

theorem certified {c : Capture} (ok : c.checked = true) : Certified c := by
  obtain ⟨source,valid,found,packed⟩ := of_decide_eq_true ok
  obtain ⟨eq,hot⟩ := recovered valid packed
  obtain ⟨r,m⟩ := matched hot
  have exactLayout : r = c.layout := Option.some.inj ((selected m).2.symm.trans found)
  subst r
  have cert := Zyme.check_sound _ source
  obtain ⟨_,stack,target⟩ := join valid packed
  have actual : Zyme.invoke c.source = Direct.forward := stack
  have dag := (Zyme.implementation cert).symm.trans actual
  exact ⟨cert,Zyme.check_sound _ valid,byte_exact valid m,eq,rebuilt m,m.ids.symm,
    (job_meaning cert).trans dag,actual,dag,target,fun _ => agrees valid packed⟩

end PassGraph
