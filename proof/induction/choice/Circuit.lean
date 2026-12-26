import Closure
import Checks
import Quote
import Rewards

namespace Selector

open Zyme

def graph : List Node :=
  [.slot 0,.slot 1,.slot 2,.slot 3,.slot 4,
   .slot 5,.slot 6,.slot 7,.lit 1,.lit 10000,
   .lit 300,.lit 1000,.lit 1,.bin .ge 0 1,.bin .sat 0 1,
   .bin .mul 14 9,.bin .mul 0 10,.bin .add 16 8,.bin .ge 15 17,.bin .div 0 1,
   .bin .ge 19 11,.bin .gate 18 12,.bin .gate 20 12,.lit 300,.lit 1000,
   .lit 2,.bin .ge 2 3,.bin .and 13 26,.bin .sat 2 3,.bin .mul 28 9,
   .bin .mul 2 23,.bin .add 30 8,.bin .ge 29 31,.bin .div 2 3,.bin .ge 33 24,
   .bin .gate 32 25,.bin .add 21 35,.bin .gate 34 25,.bin .add 22 37,.lit 0,
   .lit 100,.lit 4,.bin .ge 4 5,.bin .and 27 42,.bin .sat 4 5,
   .bin .mul 44 9,.bin .mul 4 39,.bin .add 46 8,.bin .ge 45 47,.bin .div 4 5,
   .bin .ge 49 40,.bin .gate 48 41,.bin .add 36 51,.bin .gate 50 41,.bin .add 38 53,
   .lit 0,.lit 100,.lit 8,.bin .ge 6 7,.bin .and 43 58,
   .bin .sat 6 7,.bin .mul 60 9,.bin .mul 6 55,.bin .add 62 8,.bin .ge 61 63,
   .bin .div 6 7,.bin .ge 65 56,.bin .gate 64 57,.bin .add 52 67,.bin .gate 66 57,
   .bin .add 54 69,.bin .gate 59 68,.root .num 71,.root .num 70]

structure Cell where
  within : Value
  delta : Value
  change : Value
  margin : Value
  threshold : Value
  improved : Value
  ratio : Value
  met : Value
  win : Value
  hit : Value

def cell (x y tol goal weight : UInt64) : Cell :=
  let within := applyOp .ge (some x) (some y)
  let delta := applyOp .sat (some x) (some y)
  let change := applyOp .mul delta (some 10000)
  let margin := applyOp .mul (some x) (some tol)
  let threshold := applyOp .add margin (some 1)
  let improved := applyOp .ge change threshold
  let ratio := applyOp .div (some x) (some y)
  let met := applyOp .ge ratio (some goal)
  ⟨within,delta,change,margin,threshold,improved,ratio,met,
     applyOp .gate improved (some weight),applyOp .gate met (some weight)⟩

def finish (a b c d : Cell) : Result :=
  let ab := applyOp .and a.within b.within
  let abc := applyOp .and ab c.within
  let safe := applyOp .and abc d.within
  let w₂ := applyOp .add a.win b.win
  let w₃ := applyOp .add w₂ c.win
  let wins := applyOp .add w₃ d.win
  let h₂ := applyOp .add a.hit b.hit
  let h₃ := applyOp .add h₂ c.hit
  let hits := applyOp .add h₃ d.hit
  let chosen := applyOp .gate safe wins
  observe ⟨[],[(.num,hits),(.num,chosen)],[chosen,
    hits,d.hit,wins,d.win,d.met,d.ratio,d.improved,d.threshold,d.margin,d.change,d.delta,safe,d.within,
    h₃,c.hit,w₃,c.win,c.met,c.ratio,c.improved,c.threshold,c.margin,c.change,c.delta,abc,c.within,
    h₂,b.hit,w₂,b.win,b.met,b.ratio,b.improved,b.threshold,b.margin,b.change,b.delta,ab,b.within,
    a.hit,a.win,a.met,a.ratio,a.improved,a.threshold,a.margin,a.change,a.delta,a.within]⟩

def computeMasks (ρ : Inputs) : Result :=
  finish (cell (ρ 0) (ρ 1) 300 1000 1) (cell (ρ 2) (ρ 3) 300 1000 2)
    (cell (ρ 4) (ρ 5) 0 100 4) (cell (ρ 6) (ρ 7) 0 100 8)

set_option maxRecDepth 4096 in
set_option maxHeartbeats 2500000 in
theorem circuit (ρ : Inputs) : evalDag ρ graph = computeMasks ρ := by
  rw [← dag_observe,Snapshot.strip]
  rfl

theorem checkedJob {p : Packet} (valid : check p = some ())
    (source : parseJob p.job = some graph) (ρ : Inputs) :
    invoke p ρ = computeMasks ρ ∧ meaning p ρ = computeMasks ρ := by
  obtain ⟨j,s,g,hj,hs,hg,_,_,_,_,_,_,run⟩ := check_sound p valid
  rw [source] at hj
  cases hj
  rw [invoke,meaning,hs,hg,← circuit]
  exact ⟨(run ρ).1.symm,(run ρ).2.symm⟩

end Selector

run_cmd Rewards.audit [``Selector.circuit,``Selector.checkedJob]
