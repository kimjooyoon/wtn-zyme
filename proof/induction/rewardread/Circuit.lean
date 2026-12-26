import Routing

namespace RewardRead

open Zyme

def route (f : Facts) (n : UInt64) (cost paid : Value) (prior : List Value) :=
  let pub := applyOp .eq (bit f.published) (some 1)
  let own := applyOp .eq (bit f.own) (some 1)
  let access := applyOp .and pub own
  let outsider := applyOp .eq (bit f.own) (some 0)
  let denied := applyOp .and pub outsider
  let absent := applyOp .eq (bit f.exists_) (some 0)
  let missing := applyOp .and access absent
  let present := applyOp .eq (bit f.exists_) (some 1)
  let found := applyOp .and access present
  let given := applyOp .eq (bit f.given) (some 1)
  let payer := applyOp .eq (bit f.payer) (some 1)
  let recipient := applyOp .eq (bit f.recipient) (some 1)
  let distinct := applyOp .eq (bit f.distinct) (some 1)
  let pos := applyOp .ge paid (some 1)
  let funded := applyOp .and given payer
  let pair := applyOp .and funded recipient
  let safe := applyOp .and pair distinct
  let valid := applyOp .and safe pos
  let settled := applyOp .and found valid
  let matching := applyOp .eq (bit f.same) (some 1)
  let received := applyOp .and settled matching
  let forbidden := applyOp .gate denied (some 1)
  let active := applyOp .eq (bit f.retracted) (some 0)
  let waiting := applyOp .and missing active
  let pending := applyOp .gate waiting (some 2)
  let retired := applyOp .eq (bit f.retracted) (some 1)
  let withdrawn := applyOp .and missing retired
  let revoked := applyOp .gate withdrawn (some 3)
  let validNum := applyOp .gate valid (some 1)
  let invalid := applyOp .eq validNum (some 0)
  let ambiguous := applyOp .and found invalid
  let unknown := applyOp .gate ambiguous (some 4)
  let different := applyOp .eq (bit f.same) (some 0)
  let duplicate := applyOp .and settled different
  let other := applyOp .gate duplicate (some 5)
  totals (other::duplicate::different::unknown::ambiguous::invalid::validNum::revoked::
    withdrawn::retired::pending::waiting::active::forbidden::received::matching::
    settled::valid::safe::pair::funded::pos::distinct::recipient::payer::given::found::
    present::missing::absent::denied::outsider::pub::access::own::pub::prior)
    (some n) cost paid received forbidden pending revoked unknown other

def circuit (f : Facts) (n : UInt64) :=
  let q := applyOp .div (some n) (some 20)
  let r := applyOp .rem (some n) (some 20)
  let extra := applyOp .ge r (some 1)
  let add := applyOp .gate extra (some 1)
  let cost := applyOp .add q add
  let paid := applyOp .sub (some n) cost
  route f n cost paid [paid,cost,add,extra,r,q]

theorem gate_ok (b : Bool) (k : UInt64) :
    (applyOp .gate (bit b) (some k)).isSome = true := by cases b <;> rfl

theorem route_exact (f : Facts) (n : UInt64) (prior : List Value) (ok : prior.all Option.isSome = true) :
    route f n (some (charge n)) (some (net n)) prior = typed (output f n) := by
  simp only [route,yes,no,positive,both,unit_gate]
  rw [forget]
  · exact flags_exact f.published f.own f.retracted f.exists_ (qualified f n) f.same n
  · simp only [List.all_cons,ok,gate_ok]
    rfl

theorem exact_circuit (f : Facts) (n : UInt64) :
    circuit f n = typed (output f n) := by
  have div : applyOp .div (some n) (some 20) = some (n / 20) := rfl
  have rem : applyOp .rem (some n) (some 20) = some (n % 20) := rfl
  have ge : applyOp .ge (some (n % 20)) (some 1) = bit (enabled (n % 20)) := rfl
  simp only [circuit,div,rem,ge,unit_gate,increment,subtract]
  exact route_exact _ _ _ rfl

def source (p : Packet) (f : Facts) (n : UInt64) :=
  (parseJob p.job).bind fun j => evalDag (input f n) j

def Faithful (p : Packet) :=
  Preserves p ∧ ∀ f n,
    source p f n = typed (output f n) ∧ invoke p (input f n) = typed (output f n) ∧
    meaning p (input f n) = typed (output f n)

theorem compiled {p : Packet} (ok : check p = some ())
    (expand : ∀ f n, source p f n = circuit f n) : Faithful p := by
  have h := check_sound p ok
  refine ⟨h,?_⟩
  obtain ⟨j,s,q,hj,hs,hq,_,_,_,_,_,_,he⟩ := h
  intro f n
  have eq := (expand f n).trans (exact_circuit f n)
  refine ⟨eq,?_⟩
  simp only [source,invoke,meaning,hj,hs,hq,Option.bind_eq_bind,Option.bind_some] at eq ⊢
  exact ⟨(he _).1.symm.trans eq,(he _).2.symm.trans eq⟩

theorem disclose {p : Packet} (h : Faithful p) (f : Facts) (n : UInt64) :
    invoke p (input f n) = typed [6,n,charge n,net n] ↔
      f.published ∧ f.own ∧ f.exists_ ∧ f.given ∧ f.payer ∧ f.recipient ∧ f.distinct ∧
      f.same ∧ Book.fee n.toNat < n.toNat := by
  rw [(h.2 f n).2.1,← visible,output,payload]
  split
  · exact iff_of_true rfl ‹_›
  · rename_i hidden
    simp [typed,hidden]

theorem redact {p : Packet} (h : Faithful p) (f : Facts) (n : UInt64)
    (no : status f n ≠ 6) :
    invoke p (input f n) = typed [status f n,0,0,0] := by
  rw [(h.2 f n).2.1,private_row f n no]

end RewardRead
