import LiveRewardFlow
import LiveBinding
namespace RewardRevision
open RewardFlow
def p0 : Sample := ⟨[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0],[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0],⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0]⟩,[0, 2],[2, 2],[none,some (19,0),some (18,0),none],⟨[(900,none),(95,none)],0,5,0⟩,⟨[(800,none),(190,none)],0,10,0⟩,⟨[(700,none),(285,none)],0,15,0⟩⟩
theorem bound0 : Verified packet c0 c1 p0 := verify compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``bound0]
def p1 : Sample := ⟨[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0],[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0],⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 0, 190, 5, 5, 0]⟩,[0, 2],[2, 2],[none,some (19,0),some (18,0),none],⟨[(900,none),(95,none)],5,0,0⟩,⟨[(800,none),(190,none)],5,5,0⟩,⟨[(700,none),(285,none)],5,10,0⟩⟩
theorem bound1 : Verified packet c3 c4 p1 := verify compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``bound1]
def p2 : Sample := ⟨[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0],[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0],⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 1, 189, 5, 5, 0]⟩,[0, 2],[2, 2],[none,some (19,0),some (18,0),none],⟨[(900,none),(95,some 94)],5,0,0⟩,⟨[(800,none),(190,some 189)],5,5,0⟩,⟨[(700,none),(285,some 284)],5,10,0⟩⟩
theorem bound2 : Verified packet c6 c7 p2 := verify compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``bound2]
def p3 : Sample := ⟨[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0],[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0],⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 0, 800, 0, 0, 0, 2, 188, 5, 5, 0]⟩,[0, 2],[2, 2],[none,some (19,0),some (18,0),none],⟨[(900,none),(95,some 93)],5,0,0⟩,⟨[(800,none),(190,some 188)],5,5,0⟩,⟨[(700,none),(285,some 283)],5,10,0⟩⟩
theorem bound3 : Verified packet c9 c10 p3 := verify compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``bound3]
def p4 : Sample := ⟨[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0],[1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0],⟨⟨1,4,10,2,2,1,1,100,1,1,1⟩,⟨1,10,1,1,2,100,5,95⟩,[1, 800, 0, 0, 0, 0, 190, 0, 10, 0, 0]⟩,[0, 2],[2, 2],[none,some (19,0),some (18,0),none],⟨[(900,some 0),(95,some 0)],5,0,0⟩,⟨[(800,some 0),(190,some 0)],10,0,0⟩,⟨[(700,some 0),(285,some 0)],15,0,0⟩⟩
theorem bound4 : Verified packet c12 c13 p4 := verify compiledPacket.1 compiledPacket.2 (by decide +kernel)
run_cmd Rewards.audit [``bound4]
end RewardRevision
