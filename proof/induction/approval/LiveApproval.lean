import Link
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
open Approval Octets
def revision : Bytes := [52, 56, 102, 97, 97, 50, 53, 100, 51, 54, 102, 102, 56, 53, 55, 55, 57, 101, 55, 101, 101, 101, 56, 50, 54, 49, 101, 98, 101, 98, 50, 53, 48, 54, 48, 100, 51, 98, 52, 51]
def original : Bytes := [170, 0, 0, 0, 147, 3, 23, 198, 0, 0, 0, 162, 187, 178, 152, 110, 131, 112, 175, 108, 133, 114, 103, 16, 12, 38, 53, 219, 48, 232, 233, 18, 59, 225, 233, 87, 215, 193, 35, 194, 173, 116, 45, 127, 239, 247, 142, 205, 233, 207, 168, 177, 86, 14, 226, 197, 40, 63, 125, 107, 10, 209, 205, 41, 105, 10, 177, 185, 29, 55, 24, 83, 33, 253, 1, 65, 152, 18, 42, 22, 99, 229, 5, 244, 179, 233, 35, 75, 231, 182, 171, 182, 218, 224, 9, 232, 193, 41, 208, 174, 168, 239, 112, 219, 13, 51, 75, 189, 17, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 81, 82, 127, 190, 23, 154, 147, 177, 154, 12, 154, 112, 89, 146, 10, 101, 239, 213, 116, 229, 65, 106, 3, 38, 210, 62, 39, 253, 20, 183, 199, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 170, 5, 1, 0, 7, 0, 107, 105, 116, 46, 112, 49, 54]
def oldPin : Bytes := [187, 178, 152, 110, 131, 112, 175, 108, 133, 114, 103, 16, 12, 38, 53, 219, 48, 232, 233, 18, 59, 225, 233, 87, 215, 193, 35, 194, 173, 116, 45, 127]
def newPin : Bytes := [53, 74, 110, 184, 116, 245, 137, 153, 178, 188, 213, 96, 85, 62, 51, 63, 149, 124, 242, 246, 104, 124, 143, 11, 188, 20, 11, 111, 223, 29, 106, 241]
def ledger : Bytes := [152, 18, 42, 22, 99, 229, 5, 244, 179, 233, 35, 75, 231, 182, 171, 182, 218, 224, 9, 232, 193, 41, 208, 174, 168, 239, 112, 219, 13, 51, 75, 189]
def policy (f : Bytes → Bytes) : Approval.Policy := ⟨oldPin,newPin,f⟩
theorem origin : Shape oldPin ledger 17 original := by decide +kernel
theorem width : original.length = 174 ∧ newPin.length = 32 ∧ oldPin.length = 32 := by decide +kernel
def row0 := inputs 8609466 2690689 19423232 19423232 304 1 76676 176
def check0 : Support := paired [⟨8641691,2743443⟩,⟨8566081,2624391⟩,⟨8695364,2643672⟩,⟨8513375,2634111⟩,⟨8637051,2714786⟩,⟨8539096,2649080⟩,⟨8597249,2800604⟩,⟨8696189,2690689⟩,⟨8609466,2786148⟩] [⟨19423232,19423232⟩,⟨19423232,19423232⟩,⟨19423232,19423232⟩] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232]
theorem domain0 : Legal row0 := by simp only [Legal,Input]; decide +kernel
theorem masks0 : invoke fixture row0 = some [(.num,13),(.num,12)] := by rw [(acceptedInputs domain0).1]; decide +kernel
theorem final0 : outcomes check0 (invoke fixture row0) = shown 13 12 := by rw [masks0]; decide +kernel
def request0 : Bytes := [13, 37, 81, 162, 121, 200, 205, 34, 32, 161, 139, 167, 180, 63, 90, 121, 120, 44, 114, 183, 151, 59, 120, 117, 97, 122, 150, 149, 17, 50, 188, 192]
def wirePin0 : Bytes := [194, 98, 215, 207, 75, 9, 70, 67, 143, 186, 232, 60, 168, 5, 96, 215, 228, 24, 92, 215, 223, 212, 124, 4, 24, 134, 95, 155, 114, 28, 155, 133]
def replyPin0 : Bytes := [192, 86, 36, 91, 32, 33, 236, 31, 25, 46, 121, 245, 169, 219, 47, 44, 100, 16, 32, 70, 90, 195, 40, 240, 222, 27, 245, 240, 210, 125, 247, 46]
def wire0 : Bytes := [172, 0, 0, 0, 147, 3, 25, 198, 0, 0, 0, 164, 53, 74, 110, 184, 116, 245, 137, 153, 178, 188, 213, 96, 85, 62, 51, 63, 149, 124, 242, 246, 104, 124, 143, 11, 188, 20, 11, 111, 223, 29, 106, 241, 239, 247, 142, 205, 233, 207, 168, 177, 86, 14, 226, 197, 40, 63, 125, 107, 10, 209, 205, 41, 105, 10, 177, 185, 29, 55, 24, 83, 33, 253, 1, 65, 152, 18, 42, 22, 99, 229, 5, 244, 179, 233, 35, 75, 231, 182, 171, 182, 218, 224, 9, 232, 193, 41, 208, 174, 168, 239, 112, 219, 13, 51, 75, 189, 17, 0, 15, 1, 1, 0, 0, 0, 0, 0, 0, 0, 2, 81, 82, 127, 190, 23, 154, 147, 177, 154, 12, 154, 112, 89, 146, 10, 101, 239, 213, 116, 229, 65, 106, 3, 38, 210, 62, 39, 253, 20, 183, 199, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 170, 5, 1, 0, 7, 0, 107, 105, 116, 46, 112, 49, 54]
def consent0 : Consent := ⟨revision,2,16,1,request0⟩
def record0 : Record := ⟨consent0,ledger,17,176,wirePin0,34052,replyPin0,13⟩
def bound0 : Bound := ⟨record0,wire0⟩
theorem lower0 : promote newPin 16 1 original = wire0 := by decide +kernel
theorem back0 : restore oldPin wire0 = original := by decide +kernel
def row1 := inputs 2648200 2559429 19423232 19423232 34 1 8101 176
def check1 : Support := paired [⟨2648200,2538821⟩,⟨2645192,2595663⟩,⟨2647256,2532557⟩,⟨2664192,2624912⟩,⟨2670089,2559429⟩,⟨2599759,2548325⟩,⟨2655880,2575926⟩,⟨2561534,2554637⟩,⟨2658256,2625688⟩] [⟨19423232,19423232⟩,⟨19423232,19423232⟩,⟨19423232,19423232⟩] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232] [19423232, 19423232, 19423232, 19423232, 19423232, 19423232]
theorem domain1 : Legal row1 := by simp only [Legal,Input]; decide +kernel
theorem masks1 : invoke fixture row1 = some [(.num,13),(.num,0)] := by rw [(acceptedInputs domain1).1]; decide +kernel
theorem final1 : outcomes check1 (invoke fixture row1) = shown 12 0 := by rw [masks1]; decide +kernel
def request1 : Bytes := [38, 150, 24, 207, 178, 94, 190, 241, 204, 85, 116, 107, 96, 102, 214, 189, 76, 207, 216, 165, 126, 91, 171, 134, 240, 202, 79, 198, 180, 41, 180, 195]
def wirePin1 : Bytes := [75, 49, 17, 123, 174, 12, 129, 77, 105, 177, 126, 13, 250, 66, 103, 39, 191, 22, 65, 26, 99, 218, 102, 177, 43, 5, 207, 33, 91, 171, 50, 193]
def replyPin1 : Bytes := [13, 175, 30, 204, 163, 110, 250, 223, 85, 225, 178, 219, 139, 98, 54, 225, 31, 218, 30, 31, 217, 135, 1, 217, 248, 83, 250, 120, 219, 254, 145, 57]
def wire1 : Bytes := [172, 0, 0, 0, 147, 3, 25, 198, 0, 0, 0, 164, 53, 74, 110, 184, 116, 245, 137, 153, 178, 188, 213, 96, 85, 62, 51, 63, 149, 124, 242, 246, 104, 124, 143, 11, 188, 20, 11, 111, 223, 29, 106, 241, 239, 247, 142, 205, 233, 207, 168, 177, 86, 14, 226, 197, 40, 63, 125, 107, 10, 209, 205, 41, 105, 10, 177, 185, 29, 55, 24, 83, 33, 253, 1, 65, 152, 18, 42, 22, 99, 229, 5, 244, 179, 233, 35, 75, 231, 182, 171, 182, 218, 224, 9, 232, 193, 41, 208, 174, 168, 239, 112, 219, 13, 51, 75, 189, 17, 0, 15, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 81, 82, 127, 190, 23, 154, 147, 177, 154, 12, 154, 112, 89, 146, 10, 101, 239, 213, 116, 229, 65, 106, 3, 38, 210, 62, 39, 253, 20, 183, 199, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 170, 5, 1, 0, 7, 0, 107, 105, 116, 46, 112, 49, 54]
def consent1 : Consent := ⟨revision,2,16,0,request1⟩
def record1 : Record := ⟨consent1,ledger,17,176,wirePin1,3442,replyPin1,12⟩
def bound1 : Bound := ⟨record1,wire1⟩
theorem lower1 : promote newPin 16 0 original = wire1 := by decide +kernel
theorem back1 : restore oldPin wire1 = original := by decide +kernel
def records := [record0, record1]
def failing : Host Nat := fun s _ => (s+1,.fault 21 17)
theorem matched0 (f : Bytes → Bytes) (pinned : f wire0 = wirePin0) :
    Approval.bind (policy f) records consent0 original = .ok bound0 := by
  apply authorized.mpr
  refine ⟨?_,?_,?_,?_,?_,pinned⟩
  · decide +kernel
  · decide +kernel
  · decide +kernel
  · exact origin
  · exact lower0.symm

theorem routed0 (f : Bytes → Bytes) (pinned : f wire0 = wirePin0) :
    ([0,1,2,3] : List Selector.Id).map (fun i => Approval.lower (policy f) records i consent0 original) =
      [.ok (some bound0),.ok none,.ok (some bound0),.ok (some bound0)] := by
  simp only [Approval.lower, matched0 f pinned]
  rfl

theorem linked0 (f : Bytes → Bytes) (pinned : f wire0 = wirePin0) {b : Bound}
    (auth : Authorized (policy f) records consent0 original b) :
    Attested b check0 (invoke fixture row0) := by
  have h := authorized.mpr auth
  rw [matched0 f pinned] at h
  cases h
  refine ⟨_,_,masks0,?_⟩
  decide +kernel

theorem effects0 (f : Bytes → Bytes) (pinned : f wire0 = wirePin0) (rpc : Bytes)
    (pin : f rpc = request0) (i : Selector.Id) {σ : Type} (s : σ) (host : Host σ) :
    (run (policy f) host s (prepare (policy f) records i consent0 original rpc)).calls ≠ [] ↔
      (1 ≤ rpc.length ∧ rpc.length ≤ 1048576) ∧ Eligible row0 check0 i := by
  have h : {consent0 with request := (policy f).digest rpc} = consent0 := by
    change {consent0 with request := f rpc} = _
    rw [pin]
    rfl
  have bound : ∀ b, Authorized (policy f) records
      {consent0 with request := (policy f).digest rpc} original b →
      Attested b check0 (invoke fixture row0) := by
    rw [h]
    exact fun _ => linked0 f pinned
  rw [dispatch valid source domain0 bound,h]
  have yes : ∃ b, Authorized (policy f) records consent0 original b :=
    ⟨_,authorized.mp (matched0 f pinned)⟩
  rw [and_iff_right yes]

theorem failed0 (f : Bytes → Bytes) (pinned : f wire0 = wirePin0) :
    run (policy f) failing 0 (Approval.lower (policy f) records 2 consent0 original) =
      ⟨1,[⟨[3,2,3],wire0⟩],.fault 21 17⟩ := by
  simp only [Approval.lower,matched0 f pinned]
  rfl

theorem held0 (f : Bytes → Bytes) (pinned : f wire0 = wirePin0) :
    run (policy f) failing 0 (Approval.lower (policy f) records 1 consent0 original) =
      ⟨0,[],.ok none⟩ := by
  simp only [Approval.lower,matched0 f pinned]
  rfl
theorem matched1 (f : Bytes → Bytes) (pinned : f wire1 = wirePin1) :
    Approval.bind (policy f) records consent1 original = .ok bound1 := by
  apply authorized.mpr
  refine ⟨?_,?_,?_,?_,?_,pinned⟩
  · decide +kernel
  · decide +kernel
  · decide +kernel
  · exact origin
  · exact lower1.symm

theorem routed1 (f : Bytes → Bytes) (pinned : f wire1 = wirePin1) :
    ([0,1,2,3] : List Selector.Id).map (fun i => Approval.lower (policy f) records i consent1 original) =
      [.ok none,.ok none,.ok (some bound1),.ok (some bound1)] := by
  simp only [Approval.lower, matched1 f pinned]
  rfl

theorem linked1 (f : Bytes → Bytes) (pinned : f wire1 = wirePin1) {b : Bound}
    (auth : Authorized (policy f) records consent1 original b) :
    Attested b check1 (invoke fixture row1) := by
  have h := authorized.mpr auth
  rw [matched1 f pinned] at h
  cases h
  refine ⟨_,_,masks1,?_⟩
  decide +kernel

theorem effects1 (f : Bytes → Bytes) (pinned : f wire1 = wirePin1) (rpc : Bytes)
    (pin : f rpc = request1) (i : Selector.Id) {σ : Type} (s : σ) (host : Host σ) :
    (run (policy f) host s (prepare (policy f) records i consent1 original rpc)).calls ≠ [] ↔
      (1 ≤ rpc.length ∧ rpc.length ≤ 1048576) ∧ Eligible row1 check1 i := by
  have h : {consent1 with request := (policy f).digest rpc} = consent1 := by
    change {consent1 with request := f rpc} = _
    rw [pin]
    rfl
  have bound : ∀ b, Authorized (policy f) records
      {consent1 with request := (policy f).digest rpc} original b →
      Attested b check1 (invoke fixture row1) := by
    rw [h]
    exact fun _ => linked1 f pinned
  rw [dispatch valid source domain1 bound,h]
  have yes : ∃ b, Authorized (policy f) records consent1 original b :=
    ⟨_,authorized.mp (matched1 f pinned)⟩
  rw [and_iff_right yes]

theorem failed1 (f : Bytes → Bytes) (pinned : f wire1 = wirePin1) :
    run (policy f) failing 0 (Approval.lower (policy f) records 2 consent1 original) =
      ⟨1,[⟨[3,2,3],wire1⟩],.fault 21 17⟩ := by
  simp only [Approval.lower,matched1 f pinned]
  rfl

theorem held1 (f : Bytes → Bytes) (pinned : f wire1 = wirePin1) :
    run (policy f) failing 0 (Approval.lower (policy f) records 1 consent1 original) =
      ⟨0,[],.ok none⟩ := by
  simp only [Approval.lower,matched1 f pinned]
  rfl
run_cmd Rewards.audit [``valid,``source,``allRows,``acceptedInputs,``verdictProof,``origin,``width,``domain0,``masks0,``final0,``lower0,``back0,``domain1,``masks1,``final1,``lower1,``back1,``matched0,``routed0,``linked0,``effects0,``failed0,``held0,``matched1,``routed1,``linked1,``effects1,``failed1,``held1]
