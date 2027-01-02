import BoundReceipt
namespace RewardFlow
def packet : Zyme.Packet := ⟨[[10, 0], [10, 1], [10, 2], [10, 3], [40, 0, 0], [54, 4], [48, 0], [48, 1], [48, 2], [48, 3]],[10, 0, 4, 11, 1, 0, 40, 54, 48, 10, 1, 48, 10, 2, 48, 10, 3, 48],4,[[10, 0, 0], [40, 0, 0], [10, 1, 0], [10, 2, 0], [10, 3, 0]],[[9, 1, 0], [0, 0, 0], [0, 2, 0], [0, 3, 0], [0, 4, 0]],[(2, 10, 1, 0, 0, []), (2, 40, 4, 0, 0, [0, 0]), (2, 10, 1, 0, 1, []), (2, 10, 1, 0, 2, []), (2, 10, 1, 0, 3, []), (3, 9, 4, 0, 0, [1]), (3, 0, 1, 0, 0, [0]), (3, 0, 1, 0, 0, [2]), (3, 0, 1, 0, 0, [3]), (3, 0, 1, 0, 0, [4])],[5, 6, 7, 8, 9]⟩
theorem compiledPacket : Zyme.check packet = some () ∧ Adaptive.Direct.detects packet 4 [] 255 = true := by decide +kernel
run_cmd Rewards.audit [``compiledPacket]
def c0 : Capture := ⟨1,[⟨2,1,0,1000⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 0, 95, 0, 5, 0]⟩,⟨⟨1,2,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0]⟩],[0, 2],[(1,9)],⟨2,[⟨0,⟨2,1,0,1000⟩,[1, 0, 1000, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 0, 95, 0, 5, 0]⟩],.inr ⟨[],[1, 0, 900, 0, 0, 0, 0, 95, 0, 5, 0],2,2⟩⟩,[0, 900, 0, 95, 0, 0, 0, 0, 0, 5, 0, 1]⟩
theorem capture0 : c0.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture0]
theorem reject0 : {c0 with ids := [(1,10)]}.checked = false := reject_key c0 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject0]
def c1 : Capture := ⟨1,[⟨2,1,0,1000⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 0, 95, 0, 5, 0]⟩,⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0]⟩],[0, 0],[(1,9),(1,10)],⟨3,[⟨0,⟨2,1,0,1000⟩,[1, 0, 1000, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 0, 95, 0, 5, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0],3,3⟩⟩,[0, 800, 0, 190, 0, 0, 0, 0, 0, 10, 0, 2]⟩
theorem capture1 : c1.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture1]
theorem reject1 : {c1 with ids := [(1,10),(1,9)]}.checked = false := reject_key c1 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject1]
def c2 : Capture := ⟨1,[⟨2,1,0,1000⟩],[⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 0, 95, 0, 5, 0]⟩,⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0]⟩],[0, 0],[(1,10),(1,9)],⟨3,[⟨0,⟨2,1,0,1000⟩,[1, 0, 1000, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 0, 95, 0, 5, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0],3,3⟩⟩,[0, 800, 0, 190, 0, 0, 0, 0, 0, 10, 0, 2]⟩
theorem capture2 : c2.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture2]
theorem reject2 : {c2 with ids := [(1,9),(1,10)]}.checked = false := reject_key c2 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject2]
theorem alias0 : events c0.attempts = events c1.attempts ∧ c0.trace ≠ c1.trace ∧ c0.balances ≠ c1.balances ∧ c1.trace = c2.trace ∧ c1.ids ≠ c2.ids ∧ c1.balances = c2.balances := by decide +kernel
run_cmd Rewards.audit [``alias0]
def c3 : Capture := ⟨1,[⟨3,1,0,5⟩,⟨2,1,0,995⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 0, 95, 5, 0, 0]⟩,⟨⟨1,2,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0]⟩],[0, 2],[(1,9)],⟨3,[⟨0,⟨3,1,0,5⟩,[1, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,995⟩,[1, 5, 995, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 0, 95, 5, 0, 0]⟩],.inr ⟨[],[1, 0, 900, 0, 0, 0, 0, 95, 5, 0, 0],3,3⟩⟩,[0, 900, 0, 95, 0, 0, 0, 0, 5, 0, 0, 1]⟩
theorem capture3 : c3.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture3]
theorem reject3 : {c3 with ids := [(1,10)]}.checked = false := reject_key c3 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject3]
def c4 : Capture := ⟨1,[⟨3,1,0,5⟩,⟨2,1,0,995⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 0, 95, 5, 0, 0]⟩,⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0]⟩],[0, 0],[(1,9),(1,10)],⟨4,[⟨0,⟨3,1,0,5⟩,[1, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,995⟩,[1, 5, 995, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 0, 95, 5, 0, 0]⟩,⟨3,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0],4,4⟩⟩,[0, 800, 0, 190, 0, 0, 0, 0, 5, 5, 0, 2]⟩
theorem capture4 : c4.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture4]
theorem reject4 : {c4 with ids := [(1,10),(1,9)]}.checked = false := reject_key c4 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject4]
def c5 : Capture := ⟨1,[⟨3,1,0,5⟩,⟨2,1,0,995⟩],[⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 0, 95, 5, 0, 0]⟩,⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0]⟩],[0, 0],[(1,10),(1,9)],⟨4,[⟨0,⟨3,1,0,5⟩,[1, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,995⟩,[1, 5, 995, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 0, 95, 5, 0, 0]⟩,⟨3,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0],4,4⟩⟩,[0, 800, 0, 190, 0, 0, 0, 0, 5, 5, 0, 2]⟩
theorem capture5 : c5.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture5]
theorem reject5 : {c5 with ids := [(1,9),(1,10)]}.checked = false := reject_key c5 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject5]
theorem alias3 : events c3.attempts = events c4.attempts ∧ c3.trace ≠ c4.trace ∧ c3.balances ≠ c4.balances ∧ c4.trace = c5.trace ∧ c4.ids ≠ c5.ids ∧ c4.balances = c5.balances := by decide +kernel
run_cmd Rewards.audit [``alias3]
def c6 : Capture := ⟨1,[⟨3,1,0,6⟩,⟨2,1,0,994⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 1, 94, 5, 0, 0]⟩,⟨⟨1,2,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0]⟩],[0, 2],[(1,9)],⟨3,[⟨0,⟨3,1,0,6⟩,[1, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,994⟩,[1, 6, 994, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 1, 94, 5, 0, 0]⟩],.inr ⟨[],[1, 0, 900, 0, 0, 0, 1, 94, 5, 0, 0],3,3⟩⟩,[0, 900, 1, 94, 0, 0, 0, 0, 5, 0, 0, 1]⟩
theorem capture6 : c6.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture6]
theorem reject6 : {c6 with ids := [(1,10)]}.checked = false := reject_key c6 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject6]
def c7 : Capture := ⟨1,[⟨3,1,0,6⟩,⟨2,1,0,994⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 1, 94, 5, 0, 0]⟩,⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0]⟩],[0, 0],[(1,9),(1,10)],⟨4,[⟨0,⟨3,1,0,6⟩,[1, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,994⟩,[1, 6, 994, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 1, 94, 5, 0, 0]⟩,⟨3,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0],4,4⟩⟩,[0, 800, 1, 189, 0, 0, 0, 0, 5, 5, 0, 2]⟩
theorem capture7 : c7.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture7]
theorem reject7 : {c7 with ids := [(1,10),(1,9)]}.checked = false := reject_key c7 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject7]
def c8 : Capture := ⟨1,[⟨3,1,0,6⟩,⟨2,1,0,994⟩],[⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 1, 94, 5, 0, 0]⟩,⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0]⟩],[0, 0],[(1,10),(1,9)],⟨4,[⟨0,⟨3,1,0,6⟩,[1, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,994⟩,[1, 6, 994, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 1, 94, 5, 0, 0]⟩,⟨3,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0],4,4⟩⟩,[0, 800, 1, 189, 0, 0, 0, 0, 5, 5, 0, 2]⟩
theorem capture8 : c8.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture8]
theorem reject8 : {c8 with ids := [(1,9),(1,10)]}.checked = false := reject_key c8 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject8]
theorem alias6 : events c6.attempts = events c7.attempts ∧ c6.trace ≠ c7.trace ∧ c6.balances ≠ c7.balances ∧ c7.trace = c8.trace ∧ c7.ids ≠ c8.ids ∧ c7.balances = c8.balances := by decide +kernel
run_cmd Rewards.audit [``alias6]
def c9 : Capture := ⟨1,[⟨3,1,0,7⟩,⟨2,1,0,993⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 2, 93, 5, 0, 0]⟩,⟨⟨1,2,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0]⟩],[0, 2],[(1,9)],⟨3,[⟨0,⟨3,1,0,7⟩,[1, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,993⟩,[1, 7, 993, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 2, 93, 5, 0, 0]⟩],.inr ⟨[],[1, 0, 900, 0, 0, 0, 2, 93, 5, 0, 0],3,3⟩⟩,[0, 900, 2, 93, 0, 0, 0, 0, 5, 0, 0, 1]⟩
theorem capture9 : c9.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture9]
theorem reject9 : {c9 with ids := [(1,10)]}.checked = false := reject_key c9 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject9]
def c10 : Capture := ⟨1,[⟨3,1,0,7⟩,⟨2,1,0,993⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 2, 93, 5, 0, 0]⟩,⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0]⟩],[0, 0],[(1,9),(1,10)],⟨4,[⟨0,⟨3,1,0,7⟩,[1, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,993⟩,[1, 7, 993, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 2, 93, 5, 0, 0]⟩,⟨3,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0],4,4⟩⟩,[0, 800, 2, 188, 0, 0, 0, 0, 5, 5, 0, 2]⟩
theorem capture10 : c10.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture10]
theorem reject10 : {c10 with ids := [(1,10),(1,9)]}.checked = false := reject_key c10 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject10]
def c11 : Capture := ⟨1,[⟨3,1,0,7⟩,⟨2,1,0,993⟩],[⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 900, 0, 0, 0, 2, 93, 5, 0, 0]⟩,⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0]⟩],[0, 0],[(1,10),(1,9)],⟨4,[⟨0,⟨3,1,0,7⟩,[1, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨2,1,0,993⟩,[1, 7, 993, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 0, 900, 0, 0, 0, 2, 93, 5, 0, 0]⟩,⟨3,⟨7,1,2,100⟩,[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0]⟩],.inr ⟨[],[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0],4,4⟩⟩,[0, 800, 2, 188, 0, 0, 0, 0, 5, 5, 0, 2]⟩
theorem capture11 : c11.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture11]
theorem reject11 : {c11 with ids := [(1,9),(1,10)]}.checked = false := reject_key c11 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject11]
theorem alias9 : events c9.attempts = events c10.attempts ∧ c9.trace ≠ c10.trace ∧ c9.balances ≠ c10.balances ∧ c10.trace = c11.trace ∧ c10.ids ≠ c11.ids ∧ c10.balances = c11.balances := by decide +kernel
run_cmd Rewards.audit [``alias9]
def c12 : Capture := ⟨1,[⟨3,1,0,1000⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 900, 0, 0, 0, 0, 95, 0, 5, 0, 0]⟩,⟨⟨1,2,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0]⟩],[0, 2],[(1,9)],⟨2,[⟨0,⟨3,1,0,1000⟩,[1, 1000, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨7,1,2,100⟩,[1, 900, 0, 0, 0, 0, 95, 0, 5, 0, 0]⟩],.inr ⟨[],[1, 900, 0, 0, 0, 0, 95, 0, 5, 0, 0],2,2⟩⟩,[900, 0, 95, 0, 0, 0, 0, 0, 5, 0, 0, 1]⟩
theorem capture12 : c12.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture12]
theorem reject12 : {c12 with ids := [(1,10)]}.checked = false := reject_key c12 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject12]
def c13 : Capture := ⟨1,[⟨3,1,0,1000⟩],[⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 900, 0, 0, 0, 0, 95, 0, 5, 0, 0]⟩,⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0]⟩],[0, 0],[(1,9),(1,10)],⟨3,[⟨0,⟨3,1,0,1000⟩,[1, 1000, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨7,1,2,100⟩,[1, 900, 0, 0, 0, 0, 95, 0, 5, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0]⟩],.inr ⟨[],[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0],3,3⟩⟩,[800, 0, 190, 0, 0, 0, 0, 0, 10, 0, 0, 2]⟩
theorem capture13 : c13.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture13]
theorem reject13 : {c13 with ids := [(1,10),(1,9)]}.checked = false := reject_key c13 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject13]
def c14 : Capture := ⟨1,[⟨3,1,0,1000⟩],[⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 900, 0, 0, 0, 0, 95, 0, 5, 0, 0]⟩,⟨⟨1,1,9,2,2,1,1,100,1,1,1⟩,⟨1,9,1,1,2,100,5,95⟩,[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0]⟩],[0, 0],[(1,10),(1,9)],⟨3,[⟨0,⟨3,1,0,1000⟩,[1, 1000, 0, 0, 0, 0, 0, 0, 0, 0, 0]⟩,⟨1,⟨7,1,2,100⟩,[1, 900, 0, 0, 0, 0, 95, 0, 5, 0, 0]⟩,⟨2,⟨7,1,2,100⟩,[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0]⟩],.inr ⟨[],[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0],3,3⟩⟩,[800, 0, 190, 0, 0, 0, 0, 0, 10, 0, 0, 2]⟩
theorem capture14 : c14.Verified packet := verified compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``capture14]
theorem reject14 : {c14 with ids := [(1,9),(1,10)]}.checked = false := reject_key c14 _ (by decide +kernel) (by decide +kernel)
run_cmd Rewards.audit [``reject14]
theorem alias12 : events c12.attempts = events c13.attempts ∧ c12.trace ≠ c13.trace ∧ c12.balances ≠ c13.balances ∧ c13.trace = c14.trace ∧ c13.ids ≠ c14.ids ∧ c13.balances = c14.balances := by decide +kernel
run_cmd Rewards.audit [``alias12]
end RewardFlow
