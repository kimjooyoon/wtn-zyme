import Batch
import Window

namespace Portable
open Octets Refine

structure Captured (bs : Bytes) (g : Graph) : Prop where
  checked : valid g = true
  encoded : body g = bs
  restored : ∀ d : Digest, restore d (appendDigest d bs) = some g

def sample (bs : Bytes) := (decode bs).getD ⟨.num,[]⟩

theorem capture {bs : Bytes} {g : Graph} (ok : decode bs = some g) : Captured bs g := by
  obtain ⟨good,rfl⟩ := decode_iff.mp ok
  exact ⟨good,rfl,fun d => round_trip d good⟩

theorem rejected {bs : Bytes} (ok : decode bs = none) (d : Digest) :
    restore d (appendDigest d bs) = none := by
  have got : removeDigest d (appendDigest d bs) = some bs := removeDigest_iff.mpr rfl
  simp [restore,got,ok]

def Transport (p : Zyme.Packet) (bs : Bytes) (h : Tests) : Prop :=
  ∀ d : Digest, ∃ r, restore d (appendDigest d bs) = some r ∧
      r.stage.history = [] ∧ Agrees r.stage.model h ∧
      (∀ xs, review r.stage xs = erase (review (stage p h) xs)) ∧
      (∀ data, batch (job p) p.arity r.code.length data =
        batch r.eval (Zyme.arity r.nodes) r.code.length data ∧
        batch (Zyme.invoke p) p.arity r.code.length data =
        batch r.eval (Zyme.arity r.nodes) r.code.length data)

theorem portable {p : Zyme.Packet} {g : Graph} {bs : Bytes} {h : Tests}
    (e : Captured bs g) (l : Linked p g) (t : Verified p h) : Transport p bs h := by
  intro d
  exact ⟨g,e.restored d,rfl,(retained l t).1,feedback l h,compiled_batch l⟩

theorem observed {p : Zyme.Packet} {g : Graph} {data : Bytes} {reply : Reply}
    (l : Linked p g) (r : batch g.eval (Zyme.arity g.nodes) g.code.length data = reply) :
    batch (job p) p.arity g.code.length data = reply ∧
    batch (Zyme.invoke p) p.arity g.code.length data = reply := by
  obtain ⟨jobEq,stackEq⟩ := compiled_batch l data
  exact ⟨jobEq.trans r,stackEq.trans r⟩

theorem erased_report {p : Zyme.Packet} {g : Graph} {h xs : Tests} {r : Report}
    (l : Linked p g) (prior : review (stage p h) xs = r) :
    review g.stage xs = erase r := (feedback l h xs).trans (congrArg erase prior)

end Portable
