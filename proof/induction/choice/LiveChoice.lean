import Support
open Zyme Selector
set_option maxRecDepth 8192
set_option maxHeartbeats 8000000

def inputs (a b c d e f g h : UInt64) : Inputs := fun i =>
  match i.toNat with
  | 0 => a
  | 1 => b
  | 2 => c
  | 3 => d
  | 4 => e
  | 5 => f
  | 6 => g
  | 7 => h
  | _ => 0

def outcomes (s : Support) (r : Result) :=
  ([0,1,2,3] : List Id).map fun i => decideRoute s i r

def shown (x y : Nat) :=
  ([0,1,2,3] : List Id).map fun i => some (x.testBit i.val,y.testBit i.val)
def fixture : Packet := ⟨[[10,0],[10,1],[10,2],[10,3],[10,4],[10,5],[10,6],[10,7],[1,1],[1,10000],[1,300],[1,1000],[1,1],[35,0,1],[43,0,1],[34,14,9],[34,0,10],[32,16,8],[35,15,17],[38,0,1],[35,19,11],[45,18,12],[45,20,12],[1,300],[1,1000],[1,2],[35,2,3],[41,13,26],[43,2,3],[34,28,9],[34,2,23],[32,30,8],[35,29,31],[38,2,3],[35,33,24],[45,32,25],[32,21,35],[45,34,25],[32,22,37],[1,0],[1,100],[1,4],[35,4,5],[41,27,42],[43,4,5],[34,44,9],[34,4,39],[32,46,8],[35,45,47],[38,4,5],[35,49,40],[45,48,41],[32,36,51],[45,50,41],[32,38,53],[1,0],[1,100],[1,8],[35,6,7],[41,43,58],[43,6,7],[34,60,9],[34,6,55],[32,62,8],[35,61,63],[38,6,7],[35,65,56],[45,64,57],[32,52,67],[45,66,57],[32,54,69],[45,59,68],[48,71],[48,70]],[10,0,10,1,11,1,0,11,1,0,35,10,2,10,3,11,1,0,11,1,0,35,11,3,0,11,1,0,41,10,4,10,5,11,1,0,11,1,0,35,11,3,0,11,1,0,41,10,6,10,7,11,1,0,11,1,0,35,11,3,0,11,1,0,41,11,14,0,11,14,0,43,1,16,39,0,0,0,0,0,0,11,1,0,11,1,0,34,1,44,1,0,0,0,0,0,0,11,18,0,11,1,0,34,129,11,1,0,11,1,0,32,11,4,0,11,1,0,35,129,11,1,0,11,1,0,45,11,21,0,11,21,0,43,11,9,0,34,1,44,1,0,0,0,0,0,0,11,23,0,11,1,0,34,11,7,0,32,11,2,0,11,1,0,35,130,11,1,0,11,1,0,45,11,6,0,11,1,0,32,11,24,0,11,24,0,43,11,16,0,34,128,11,26,0,11,1,0,34,11,14,0,32,11,2,0,11,1,0,35,132,11,1,0,11,1,0,45,11,6,0,11,1,0,32,11,27,0,11,27,0,43,11,23,0,34,128,11,29,0,11,1,0,34,11,21,0,32,11,2,0,11,1,0,35,136,11,1,0,11,1,0,45,11,6,0,11,1,0,32,11,31,0,11,1,0,45,48,6,6,11,43,0,11,43,0,38,1,232,3,0,0,0,0,0,0,35,11,21,0,45,11,41,0,11,41,0,38,1,232,3,0,0,0,0,0,0,35,11,16,0,45,32,11,37,0,11,37,0,38,228,35,11,9,0,45,32,11,33,0,11,33,0,38,228,35,11,2,0,45,32,48,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6],8,[[10,0,0],[10,1,0],[35,0,1],[10,2,0],[10,3,0],[35,3,4],[41,2,5],[10,4,0],[10,5,0],[35,7,8],[41,6,9],[10,6,0],[10,7,0],[35,11,12],[41,10,13],[43,0,1],[1,10000,0],[34,15,16],[1,300,0],[34,0,18],[1,1,0],[32,19,20],[35,17,21],[45,22,20],[43,3,4],[34,24,16],[34,3,18],[32,26,20],[35,25,27],[1,2,0],[45,28,29],[32,23,30],[43,7,8],[34,32,16],[1,0,0],[34,7,34],[32,35,20],[35,33,36],[1,4,0],[45,37,38],[32,31,39],[43,11,12],[34,41,16],[34,11,34],[32,43,20],[35,42,44],[1,8,0],[45,45,46],[32,40,47],[45,14,48],[38,0,1],[1,1000,0],[35,50,51],[45,52,20],[38,3,4],[35,54,51],[45,55,29],[32,53,56],[38,7,8],[1,100,0],[35,58,59],[45,60,38],[32,57,61],[38,11,12],[35,63,59],[45,64,46],[32,62,65]],[[0,49,0],[0,66,0]],[(2,10,1,0,0,[]),(2,10,1,0,1,[]),(2,35,4,0,0,[0,1]),(2,10,1,0,2,[]),(2,10,1,0,3,[]),(2,35,4,0,0,[3,4]),(2,41,4,0,0,[2,5]),(2,10,1,0,4,[]),(2,10,1,0,5,[]),(2,35,4,0,0,[7,8]),(2,41,4,0,0,[6,9]),(2,10,1,0,6,[]),(2,10,1,0,7,[]),(2,35,4,0,0,[11,12]),(2,41,4,0,0,[10,13]),(2,43,1,0,0,[0,1]),(2,1,1,0,10000,[]),(2,34,1,0,0,[15,16]),(2,1,1,0,300,[]),(2,34,1,0,0,[0,18]),(2,1,1,0,1,[]),(2,32,1,0,0,[19,20]),(2,35,4,0,0,[17,21]),(2,45,1,0,0,[22,20]),(2,43,1,0,0,[3,4]),(2,34,1,0,0,[24,16]),(2,34,1,0,0,[3,18]),(2,32,1,0,0,[26,20]),(2,35,4,0,0,[25,27]),(2,1,1,0,2,[]),(2,45,1,0,0,[28,29]),(2,32,1,0,0,[23,30]),(2,43,1,0,0,[7,8]),(2,34,1,0,0,[32,16]),(2,1,1,0,0,[]),(2,34,1,0,0,[7,34]),(2,32,1,0,0,[35,20]),(2,35,4,0,0,[33,36]),(2,1,1,0,4,[]),(2,45,1,0,0,[37,38]),(2,32,1,0,0,[31,39]),(2,43,1,0,0,[11,12]),(2,34,1,0,0,[41,16]),(2,34,1,0,0,[11,34]),(2,32,1,0,0,[43,20]),(2,35,4,0,0,[42,44]),(2,1,1,0,8,[]),(2,45,1,0,0,[45,46]),(2,32,1,0,0,[40,47]),(2,45,1,0,0,[14,48]),(2,38,1,0,0,[0,1]),(2,1,1,0,1000,[]),(2,35,4,0,0,[50,51]),(2,45,1,0,0,[52,20]),(2,38,1,0,0,[3,4]),(2,35,4,0,0,[54,51]),(2,45,1,0,0,[55,29]),(2,32,1,0,0,[53,56]),(2,38,1,0,0,[7,8]),(2,1,1,0,100,[]),(2,35,4,0,0,[58,59]),(2,45,1,0,0,[60,38]),(2,32,1,0,0,[57,61]),(2,38,1,0,0,[11,12]),(2,35,4,0,0,[63,59]),(2,45,1,0,0,[64,46]),(2,32,1,0,0,[62,65]),(3,0,1,0,0,[49]),(3,0,1,0,0,[66])],[67,68]⟩
theorem valid : Zyme.check fixture = some () := by decide +kernel
theorem source : parseJob fixture.job = some graph := by decide +kernel
theorem allRows (ρ : Inputs) : invoke fixture ρ = computeMasks ρ ∧ meaning fixture ρ = computeMasks ρ :=
  checkedJob valid source ρ
theorem acceptedInputs {ρ : Inputs} (ok : Legal ρ) :
    invoke fixture ρ = specification ρ ∧ meaning fixture ρ = specification ρ :=
  correct valid source ok
theorem verdictProof {ρ : Inputs} (ok : Legal ρ) (s : Support) (i : Id) :
    ∃ x y, decideRoute s i (invoke fixture ρ) = some (x,y) ∧
      decideRoute s i (meaning fixture ρ) = some (x,y) ∧
      Verdict (pair ρ 0 1) (pair ρ 2 3) (pair ρ 4 5) (pair ρ 6 7) s i x y :=
  rule valid source ok s i
def row0 := inputs 2342351 2388275 19156992 19156992 7 1 2913 985
def check0 : Support := historical
theorem domain0 : Legal row0 := by simp only [Legal,Input]; decide +kernel
theorem masks0 : invoke fixture row0 = some [(.num,0),(.num,0)] := by rw [(acceptedInputs domain0).1]; decide +kernel
theorem final0 : outcomes check0 (invoke fixture row0) = shown 0 0 := by rw [masks0]; decide +kernel
def row1 := inputs 2625717 2382956 19156992 19156992 19 1 4771 985
def check1 : Support := historical
theorem domain1 : Legal row1 := by simp only [Legal,Input]; decide +kernel
theorem masks1 : invoke fixture row1 = some [(.num,13),(.num,0)] := by rw [(acceptedInputs domain1).1]; decide +kernel
theorem final1 : outcomes check1 (invoke fixture row1) = shown 13 0 := by rw [masks1]; decide +kernel
def row2 := inputs 2264180 2295914 19288064 19156992 7 1 2913 174
def check2 : Support := historical
theorem domain2 : Legal row2 := by simp only [Legal,Input]; decide +kernel
theorem masks2 : invoke fixture row2 = some [(.num,0),(.num,0)] := by rw [(acceptedInputs domain2).1]; decide +kernel
theorem final2 : outcomes check2 (invoke fixture row2) = shown 0 0 := by rw [masks2]; decide +kernel
def row3 := inputs 2552545 2317633 19419136 19419136 19 1 4771 174
def check3 : Support := historical
theorem domain3 : Legal row3 := by simp only [Legal,Input]; decide +kernel
theorem masks3 : invoke fixture row3 = some [(.num,13),(.num,0)] := by rw [(acceptedInputs domain3).1]; decide +kernel
theorem final3 : outcomes check3 (invoke fixture row3) = shown 13 0 := by rw [masks3]; decide +kernel
def row4 := inputs 5542523 3269270 19419136 19419136 130 1 36605 181
def check4 : Support := historical
theorem domain4 : Legal row4 := by simp only [Legal,Input]; decide +kernel
theorem masks4 : invoke fixture row4 = some [(.num,13),(.num,12)] := by rw [(acceptedInputs domain4).1]; decide +kernel
theorem final4 : outcomes check4 (invoke fixture row4) = shown 13 12 := by rw [masks4]; decide +kernel
def row5 := inputs 8842867 3544385 19161088 19161088 304 16 76676 2454
def check5 : Support := paired [⟨8886985,3600022⟩,⟨8816365,3409313⟩,⟨8941229,3680872⟩,⟨8831020,3498252⟩,⟨8880176,3544385⟩,⟨8722810,3441495⟩,⟨8858730,3690616⟩,⟨8842867,3415144⟩,⟨8557708,4027540⟩] [⟨19161088,19161088⟩,⟨19161088,19161088⟩,⟨19161088,19161088⟩] [19161088, 19161088, 19161088, 19161088, 19161088, 19161088] [19161088, 19161088, 19161088, 19161088, 19161088, 19161088]
theorem domain5 : Legal row5 := by simp only [Legal,Input]; decide +kernel
theorem masks5 : invoke fixture row5 = some [(.num,13),(.num,0)] := by rw [(acceptedInputs domain5).1]; decide +kernel
theorem final5 : outcomes check5 (invoke fixture row5) = shown 13 0 := by rw [masks5]; decide +kernel
def row6 := inputs 2877920 2825667 19423232 19423232 34 16 8101 2454
def check6 : Support := paired [⟨2889855,2808635⟩,⟨3172151,2825667⟩,⟨2877920,2782613⟩,⟨2827842,2847585⟩,⟨2821643,2712514⟩,⟨5954620,2898270⟩,⟨3018184,2887199⟩,⟨2857161,2810579⟩,⟨2859945,2866576⟩] [⟨19292160,19292160⟩,⟨19423232,19423232⟩,⟨19423232,19423232⟩] [19292160, 19292160, 19423232, 19423232, 19423232, 19423232] [19292160, 19292160, 19423232, 19423232, 19423232, 19423232]
theorem domain6 : Legal row6 := by simp only [Legal,Input]; decide +kernel
theorem masks6 : invoke fixture row6 = some [(.num,12),(.num,0)] := by rw [(acceptedInputs domain6).1]; decide +kernel
theorem final6 : outcomes check6 (invoke fixture row6) = shown 12 0 := by rw [masks6]; decide +kernel
def row7 := inputs 8609466 2690689 19423232 19423232 304 1 76676 176
def check7 : Support := paired [⟨8641691,2743443⟩,⟨8566081,2624391⟩,⟨8695364,2643672⟩,⟨8513375,2634111⟩,⟨8637051,2714786⟩,⟨8539096,2649080⟩,⟨8597249,2800604⟩,⟨8696189,2690689⟩,⟨8609466,2786148⟩] [⟨19423232,19423232⟩,⟨19423232,19423232⟩,⟨19423232,19423232⟩] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232]
theorem domain7 : Legal row7 := by simp only [Legal,Input]; decide +kernel
theorem masks7 : invoke fixture row7 = some [(.num,13),(.num,12)] := by rw [(acceptedInputs domain7).1]; decide +kernel
theorem final7 : outcomes check7 (invoke fixture row7) = shown 13 12 := by rw [masks7]; decide +kernel
def row8 := inputs 2648200 2559429 19423232 19423232 34 1 8101 176
def check8 : Support := paired [⟨2648200,2538821⟩,⟨2645192,2595663⟩,⟨2647256,2532557⟩,⟨2664192,2624912⟩,⟨2670089,2559429⟩,⟨2599759,2548325⟩,⟨2655880,2575926⟩,⟨2561534,2554637⟩,⟨2658256,2625688⟩] [⟨19423232,19423232⟩,⟨19423232,19423232⟩,⟨19423232,19423232⟩] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232]
theorem domain8 : Legal row8 := by simp only [Legal,Input]; decide +kernel
theorem masks8 : invoke fixture row8 = some [(.num,13),(.num,0)] := by rw [(acceptedInputs domain8).1]; decide +kernel
theorem final8 : outcomes check8 (invoke fixture row8) = shown 12 0 := by rw [masks8]; decide +kernel
run_cmd Rewards.audit [``valid,``source,``allRows,``acceptedInputs,``verdictProof,``domain0,``masks0,``final0,``domain1,``masks1,``final1,``domain2,``masks2,``final2,``domain3,``masks3,``final3,``domain4,``masks4,``final4,``domain5,``masks5,``final5,``domain6,``masks6,``final6,``domain7,``masks7,``final7,``domain8,``masks8,``final8]
