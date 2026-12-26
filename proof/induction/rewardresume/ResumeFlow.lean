import ResumeWire

namespace RewardResume

open Book Rewards RewardFlow Octets

structure Sample where
  bytes : Bytes
  retry : Evidence
  next : List Evidence
  before : Row
  after : Row
  lost : Row
  status : Row
  output : Adaptive.Scan.Trace

def joined (c : Capture) (s : Journal) (next : List Evidence) :=
  log c ++ events (selected s next)

def replies (c : Capture) (s : Journal) (next : List Evidence) :=
  c.receipts ++ rows (selected s next)

theorem join_batch {c : Capture} (ok : c.checked = true) (base : transfers c.pre = [])
    {s : Journal} {data : Row} (accepted : resume c data = some s) (next : List Evidence) :
    joined c s next = batch c.source c.pre (c.attempts ++ next) ∧
    replies c s next = expected c.source c.pre (c.attempts ++ next) := by
  have part := (continued ok base accepted next).2.2.1
  rw [joined,captured ok,replies]
  change c.issued ++ events _ = c.pre ++ events (selected c.before _) ∧
    c.receipts ++ rows _ = (run {} c.pre).2 ++ rows (selected c.before _)
  rw [←part]
  simp [Capture.posts,Capture.before,Capture.issued,Capture.receipts,batch,expected,
    events,rows,List.append_assoc]

theorem resumed_flow {q : Zyme.Packet} (valid : Zyme.check q = some ())
    (hot : Adaptive.Direct.detects q 4 [] 255 = true)
    {c : Capture} (ok : c.checked = true) (base : transfers c.pre = [])
    {s : Journal} {data : Row} (accepted : resume c data = some s) (next : List Evidence)
    (size : (joined c s next).length ≤ limit) :
    let xs := joined c s next
    let rs := replies c s next
    Certified xs rs ∧ agrees q xs (visible xs rs) ∧ (run {} xs).1 = (replay s next).book := by
  obtain ⟨ready,_,pos,_⟩ := of_decide_eq_true ok
  have full : (joined c s next).length ≠ 0 := by
    rw [joined,captured ok,List.length_append]
    omega
  obtain ⟨inputs,outputs⟩ := join_batch ok base accepted next
  rw [inputs] at full size
  obtain ⟨cert,agree⟩ := compiled valid hot c.source c.pre (c.attempts ++ next) ready size full
  rw [inputs,outputs,(continued ok base accepted next).2.2.2]
  exact ⟨cert,agree,congrArg Prod.fst (RewardFlow.projected ..)⟩

def measured (c : Capture) (x : Sample) :=
  c.checked && recorded c x.bytes x.retry x.next x.before x.after x.lost x.status &&
    decide ((joined c c.final x.next).length ≤ limit ∧
      x.output = visible (joined c c.final x.next) (replies c c.final x.next))

def Verified (q : Zyme.Packet) (c : Capture) (x : Sample) : Prop :=
  let original := replay c.before (c.attempts ++ x.next)
  let exposed := record (forgotten c.final) x.retry
  openBytes c x.bytes = some c.final ∧ x.bytes = wire c ∧
  x.before = snapshot c.final ∧ x.after = snapshot original ∧
  c.status ++ x.status = codes c.before (c.attempts ++ x.next) ∧
  record c.final x.retry = c.final ∧ x.lost = snapshot exposed ∧
  (c.final.book.balance x.retry.p.recipient).total <
    (exposed.book.balance x.retry.p.recipient).total ∧
  agrees q (joined c c.final x.next) x.output ∧
  (run {} (joined c c.final x.next)).1 = original.book

theorem verify {q : Zyme.Packet} (valid : Zyme.check q = some ())
    (hot : Adaptive.Direct.detects q 4 [] 255 = true)
    {c : Capture} {x : Sample} (h : measured c x = true) :
    Verified q c x := by
  obtain ⟨main,side⟩ := Bool.and_eq_true_iff.mp h
  obtain ⟨ok,trialOk⟩ := Bool.and_eq_true_iff.mp main
  obtain ⟨size,out⟩ := of_decide_eq_true side
  obtain ⟨data,read,checked⟩ := (Option.any_eq_true _ _).mp trialOk
  unfold trial at checked
  cases bound : resume c data with
  | none => simp [bound] at checked
  | some s =>
    rw [bound] at checked
    obtain ⟨base,seen,unsafeOk,_,before,lost,after,status⟩ := of_decide_eq_true checked
    have eq := ((resume_iff ok base _ _).mp bound).2
    subst s
    have opened : openBytes c x.bytes = some c.final :=
      Option.bind_eq_some_iff.mpr ⟨data,read,bound⟩
    have bytes := ((precise ok base _ _).mp opened).2.1
    obtain ⟨_,order,_,final⟩ := continued ok base bound x.next
    obtain ⟨blocked,credit,_⟩ := lost_history _ _ seen unsafeOk
    obtain ⟨_,agree,state⟩ := resumed_flow valid hot ok base bound x.next size
    rw [←out] at agree
    rw [final] at state after
    rw [status] at order
    exact ⟨opened,bytes,before.symm,after.symm,order,blocked,lost.symm,credit,agree,state⟩

end RewardResume
