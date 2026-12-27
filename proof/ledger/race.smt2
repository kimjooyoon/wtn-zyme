(set-logic QF_LIA)
(define-fun bit ((b Bool)) Int (ite b 1 0))
(define-fun late ((t Int)) Bool (>= 7 (+ t 6)))
(define-fun rank ((p Int) (t Int)) Int
 (let ((score (+ p (div (- 7 t) 2))))
  (ite (late t) 4 (ite (> score 3) 3 score))))
(define-fun pick ((a Int) (p Int) (t Int) (b Int) (q Int) (u Int)) Int
 (let ((l (rank p t)) (r (rank q u)))
  (ite (or (> l r) (and (= l r) (<= t u))) a b)))
(define-fun oldest ((same Bool) (held-a Bool) (held-b Bool)) Int
 (ite (not held-a) 11 (ite (or same held-b) 0 22)))
(define-fun clusters ((same Bool) (base Bool)) Int (ite (and same base) 1 2))
(define-fun creator ((present Bool)) Int (ite present 3 1))
(define-fun grant ((ok Bool) (rev Int) (pin Int)) Bool (and ok (= rev pin)))
(define-fun after ((r Int) (won Bool)) Int (+ r (bit won)))
(define-fun value ((prior Int) (patch Int) (won Bool)) Int (ite won patch prior))
(define-fun first ((r Int) (p Int)) Bool (grant true r p))
(define-fun second ((r Int) (p Int) (q Int)) Bool
 (grant true (after r (first r p)) q))
(define-fun tip ((r Int) (p Int) (q Int)) Int (after (after r (first r p)) (second r p q)))
(define-fun result ((r Int) (p Int) (q Int) (v Int) (x Int) (y Int)) Int
 (value (value v x (first r p)) y (second r p q)))
(define-fun once ((cached Bool) (r Int) (p Int)) Bool (grant (not cached) r p))
(define-fun receipt ((same Bool) (committed Bool)) Int (ite same (bit committed) 2))
(define-fun reuse ((saved Int) (head Int)) Bool (= head saved))
(define-fun held ((active Bool) (owner Bool) (cancel Bool)) Bool
 (and active owner (not cancel)))
(define-fun overlap ((ww Bool) (rw Bool) (wr Bool)) Bool (or ww rw wr))
(define-fun failed ((rev1 Int) (rev2 Int) (pin1 Int) (pin2 Int)) Int
 (ite (distinct rev1 pin1) 1 (ite (distinct rev2 pin2) 2 0)))
(define-fun bundle ((rev1 Int) (rev2 Int) (pin1 Int) (pin2 Int)) Bool
 (= (failed rev1 rev2 pin1 pin2) 0))
(define-fun shared-tip ((rev Int) (same Bool) (x Int) (y Int)) Int
 (after rev (and same (bundle rev rev x y))))
(define-fun next-failed ((same Bool) (x Int) (y Int) (p Int) (q Int)) Int
 (failed 7 (shared-tip 7 same x y) p q))
(define-fun stale-set ((r Int) (a Int) (b Int) (c Int)) Int
 (+ (bit (distinct r a)) (* 2 (bit (distinct r b))) (* 4 (bit (distinct r c)))))
(define-fun answer ((copies Int) (reply Int)) Int
 (ite (and (= copies 0) (distinct reply 1)) 0
  (ite (and (= copies 1) (distinct reply 2)) 1 2)))
(define-fun retry ((state Int)) Bool (= state 3))
(define-fun submissions ((initial Int) (state Int)) Int
 (+ initial (bit (retry state))))
(define-fun repeated ((state Int)) Int
 (submissions (submissions 1 state) state))
(define-fun race-tip ((base Int)) Int (after base (grant true base base)))
(define-fun race-step ((base Int) (previous Int) (compared Bool)) Int
 (+ previous (bit (grant compared (+ base previous) base))))
(declare-const r Int)
(declare-const p Int)
(declare-const q Int)
(declare-const x Int)
(declare-const y Int)
(declare-const v Int)
(declare-const eligible Bool)
(declare-const valid Bool)
(declare-const same Bool)
(declare-const rw Bool)
(declare-const wr Bool)
(declare-const previous Int)
(declare-const n Int)
(declare-const copies Int)
(declare-const reply Int)
(declare-const a Int)
(declare-const b Int)
(declare-const t Int)
(declare-const u Int)
(declare-const pa Int)
(declare-const pb Int)
(define-fun domain () Bool
 (and (<= 0 r 1000) (<= 0 p 1001) (<= 0 q 1001)
      (<= 0 v 1000) (<= 0 x 1000) (<= 0 y 1000) (<= 0 copies 3) (<= 0 reply 2)
      (<= 1 a 64) (<= 1 b 64) (distinct a b) (<= 0 t 7) (<= 0 u 7)
      (<= 0 pa 3) (<= 0 pb 3) (<= 0 n 63)))
(define-fun selected () Int (pick a pa t b pb u))
(define-fun queue-safe ((owner Int)) Bool
 (and (or (= owner a) (= owner b))
      (=> (and (= (rank pa t) (rank pb u)) (= t u)) (= owner a))
      (=> (and (late t) (not (late u))) (= owner a))
      (=> (and (late u) (not (late t))) (= owner b))))
(define-fun barrier-safe ((count Int)) Bool
 (=> (and (= previous (ite (= n 0) 0 1)) (or (> n 0) eligible))
     (and (= count 1) (= (+ r count) (+ r 1)))))
(define-fun edit-safe ((won Bool)) Bool
 (and (=> won (and valid (= p r)))
      (=> (or (not valid) (distinct p r))
          (and (= (after r won) r) (= (value v x won) v)))))
(define-fun atomic-safe ((left Bool) (right Bool)) Bool
 (and (= left right)
      (= left (and (= p r) (= q r)))
      (=> (or (distinct r p) (distinct r q))
          (and (= (after r left) r) (= (after r right) r)
               (= (value v x left) v) (= (value v y right) v)))))
(define-fun safe () Bool
 (and (queue-safe selected)
      (=> (and same rw) (= (oldest same rw wr) 0))
      (barrier-safe (race-step r previous eligible))
      (edit-safe (grant valid r p))
      (=> (= p q) (not (and (first r p) (second r p q))))
      (=> (= p q r) (and (= (tip r p q) (+ r 1)) (= (result r p q v x y) x)))
      (=> (and (distinct p r) (distinct q r))
          (and (= (tip r p q) r) (= (result r p q v x y) v)))
      (atomic-safe (bundle r r p q) (bundle r r p q))
      (= (bundle r (shared-tip r same r r) r r) (not same))
      (=> (not (overlap same rw wr)) (and (not same) (not rw) (not wr)))
      (not (once true r p))
      (=> (not same) (= (receipt same eligible) 2))
      (not (held false valid false))
      (not (held true false false))
      (not (held true true true))
      (not (reuse r (+ r 2)))
      (= (repeated (answer copies reply)) 1)))
(define-fun compare-only () Bool
 (and domain (= n 1) (= previous 1) eligible
      (not (barrier-safe (+ previous (bit eligible))))))
(define-fun partial-write () Bool
 (and domain (= p r) (distinct q r)
      (not (atomic-safe (first r p) (first r q)))))
(define-fun stale-write () Bool
 (and domain (distinct p r) valid (not (edit-safe valid))))
(define-fun retry-unknown () Bool
 (and domain (= reply 0) (= copies 2) (= (answer copies reply) 2)
      (> (repeated (ite (= (answer copies reply) 2) 3 (answer copies reply))) 1)))
(define-fun replay-id () Bool
 (and domain (= p r) (distinct (once true r p) (grant true r p))))
(define-fun inverted-tie () Bool
 (and domain (= t u) (= pa pb) (not (queue-safe b))))
(push)
(assert domain)
(assert (not safe))
(check-sat)
(pop)
