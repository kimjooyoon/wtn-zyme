import Progress

namespace Refine

abbrev Kernel := Zyme.Inputs → Zyme.Result

def job (p : Zyme.Packet) : Kernel := fun ρ => do
  Zyme.evalDag ρ (← Zyme.parseJob p.job)

def inputs (xs : List UInt64) : Zyme.Inputs := fun i => xs[i.toNat]?.getD 0

def answer : Zyme.Result → Option Answer
  | some [(.num,x)] => some (.num x)
  | some [(.bit,x)] => some (.bit (x != 0))
  | _ => none

def ty (p : Zyme.Packet) : Option Zyme.Ty :=
  match p.roots with
  | [[0,_,0]] => some .num
  | [[9,_,0]] => some .bit
  | _ => none

def model (p : Zyme.Packet) (k : Kernel) : Model :=
  ⟨p.arity,(ty p).getD .num,fun xs => answer (k (inputs xs))⟩

def stage (p : Zyme.Packet) (history : Tests) : Stage :=
  ⟨model p (Zyme.meaning p),history⟩

def certify (p : Zyme.Packet) (history : Tests) : Bool :=
  decide (Zyme.check p = some ()) && (ty p).isSome &&
  decide (2 ≤ history.length ∧ history.length ≤ 16 ∧ 1 ≤ p.arity ∧ p.arity ≤ 8) &&
  history.all (fun x => decide (Fits (stage p history).model x))

structure Verified (p : Zyme.Packet) (history : Tests) : Prop where
  typed : (ty p).isSome = true
  packet : Zyme.Preserves p
  ready : Ready (stage p history)
  source : job p = Zyme.meaning p
  code : Zyme.invoke p = Zyme.meaning p

theorem verified {p : Zyme.Packet} {h : Tests} (ok : certify p h = true) : Verified p h := by
  simp only [certify,Bool.and_eq_true,decide_eq_true_eq,List.all_eq_true] at ok
  obtain ⟨⟨⟨accept,single⟩,lo,hi,amin,amax⟩,fits⟩ := ok
  have packet := Zyme.check_sound p accept
  refine ⟨single,packet,⟨lo,hi,amin,amax,fits⟩,?_,Zyme.implementation packet⟩
  obtain ⟨j,_,plan,hj,_,hp,_,_,_,_,_,_,eq⟩ := packet
  funext ρ
  simp only [job,Zyme.meaning,hj,hp]
  exact (eq ρ).2

def review (s : Stage) (xs : Tests) := check s.model s.history xs

theorem agrees_all {p : Zyme.Packet} {h : Tests} (ok : Verified p h) :
    Trained (model p (job p)) h ∧ Trained (model p (Zyme.invoke p)) h := by
  rw [ok.source,ok.code]
  exact ⟨ok.ready,ok.ready⟩

theorem same_report {p : Zyme.Packet} {h : Tests} (ok : Verified p h) (xs : Tests) :
    check (model p (job p)) h xs = review (stage p h) xs ∧
    check (model p (Zyme.invoke p)) h xs = review (stage p h) xs := by
  rw [ok.source,ok.code]
  exact ⟨rfl,rfl⟩

theorem update {p q : Zyme.Packet} {h j xs : Tests} {i : Nat} {got : Option Answer}
    (a : Verified p h) (b : Verified q j) (report : review (stage p h) xs = .miss i got (some j)) :
    Advance (stage p h) xs (stage q j) := ⟨a.ready,b.ready,i,got,report⟩

theorem recheck {s : Stage} {xs : Tests} {n : Nat} (report : review s xs = .pass n) :
    Agrees s.model xs := (check_pass.mp report).2.2.1

theorem chain_code {p q : Zyme.Packet} {h j : Tests} {rounds : List Tests}
    (a : Verified p h) (b : Verified q j) (path : Steps (stage p h) rounds (stage q j)) :
    ∀ x ∈ h, answer (Zyme.invoke q (inputs x.args)) = some x.expected ∧
      answer (job p (inputs x.args)) = answer (Zyme.invoke q (inputs x.args)) := by
  intro x mem
  rw [a.source,b.code]
  have good := preserved path
  exact ⟨(good.1 x mem).2.2,(good.2 x mem).symm⟩

def Regression (a b : Stage) (xs : Tests) :=
  Advance a xs b ∧ ∃ x ∈ xs, Fits a.model x ∧ ¬Fits b.model x

theorem regression {a b : Stage} {x : Example} {xs : Tests} {got later : Option Answer}
    (step : Advance a (x::xs) b)
    (prior : review a (x::xs) = .miss 1 got (some b.history))
    {next : Option Tests} (again : review b (x::xs) = .miss 0 later next) :
    Regression a b (x::xs) := by
  obtain ⟨_,front,_,_,eq,ok,len,_,_⟩ := first.mp prior
  obtain ⟨_,pre,_,_,eq2,_,zero,bad,_⟩ := first.mp again
  have nil := List.length_eq_zero_iff.mp zero.symm
  subst pre
  simp only [List.nil_append,List.cons.injEq] at eq2
  refine ⟨step,x,by simp,?_,?_⟩
  · cases front with
    | nil => contradiction
    | cons y ys =>
      have same := (List.cons.inj eq).1
      exact same.symm ▸ (agrees_cons.mp ok).1
  · rw [eq2.1]
    intro yes
    exact bad.2.2.2 (bad.2.2.1.symm.trans yes.2.2)

end Refine
