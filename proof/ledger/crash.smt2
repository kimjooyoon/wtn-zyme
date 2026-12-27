(set-logic QF_LIA)
(define-fun prefix ((f Int)) Int
 (ite (< f 7) 0 (ite (< f 15) 7 (ite (< f 22) 15 (ite (< f 30) 22
 (ite (< f 37) 30 (ite (< f 44) 37 (ite (< f 51) 44 (ite (< f 59) 51
 (ite (< f 66) 59 (ite (< f 74) 66 74)))))))))))
(define-fun tail ((seen Int) (f Int)) Int (- seen (prefix f)))
(define-fun boundary ((x Int)) Bool
 (or (= x 0) (= x 7) (= x 15) (= x 22) (= x 30) (= x 37) (= x 44)
     (= x 51) (= x 59) (= x 66) (= x 74)))
(define-fun groups ((f Int)) Int
 (ite (< (prefix f) 15) 0 (ite (< (prefix f) 59) 1 (ite (< (prefix f) 74) 2 3))))
(define-fun image-size ((g Int)) Int (ite (<= g 1) g (+ g 2)))
(define-fun withheld ((f Int)) Int
 (let ((p (prefix f)))
  (ite (or (= p 7) (= p 22)) 1
   (ite (= p 37) 2 (ite (= p 44) 3 (ite (= p 51) 4 (ite (= p 66) 5 0)))))))
(define-fun damage ((f Int) (fault Int)) Int
 (ite (and (= fault 1) (>= (prefix f) 22)) 15
  (ite (and (= fault 2) (>= (prefix f) 44)) 37
   (ite (and (= fault 3) (>= (prefix f) 59)) 51
    (ite (and (= fault 4) (>= (prefix f) 66)) 59 0)))))
(define-fun lookup ((f Int) (fault Int) (q Int)) Int
 (ite (> (damage f fault) 0) 7 (ite (<= 1 q (image-size (groups f))) q 0)))
(define-fun writes ((choice Int)) Int (ite (= choice 6) 1 0))
(define-fun retried ((f Int) (fault Int) (q Int)) Bool (> (writes (lookup f fault q)) 0))
(define-fun missing ((f Int) (ack Bool)) Bool (and ack (< (groups f) 2)))
(define-fun ready ((f Int) (ack Bool) (read Bool)) Int
 (ite (missing f ack) 3 (ite (< (groups f) 2) 0 (ite read 2 1))))
(define-fun accepted ((f Int) (ack Bool)) Int (ite (missing f ack) 4 (groups f)))
(define-fun anchor ((f Int) (a Bool) (b Bool) (c Bool)) Int
 (let ((g (groups f)))
  (ite (and c (>= g 3)) 3 (ite (and b (>= g 2)) 2 (ite (and a (>= g 1)) 1 0)))))
(define-fun suffix ((f Int) (start Int)) Int
 (let ((g (groups f)))
  (ite (> start g) 999 (ite (= start g) 0
   (ite (= g 1) 9 (ite (= g 2) (ite (= start 0) 92 2)
    (ite (= start 0) 921 (ite (= start 1) 21 1))))))))
(define-fun work ((f Int)) Int (- (image-size (groups f)) 1))
(define-fun bound-cursor ((same-log Bool) (same-position Bool) (same-root Bool)) Bool
 (and same-log same-position same-root))
(define-fun advance ((f Int) (used Int) (budget Int)) Int
 (ite (< (+ used budget) (work f)) (+ used budget) (work f)))
(define-fun visible ((f Int) (used Int) (budget Int)) Int
 (let ((n (advance f used budget))) (ite (< n 3) 1 (- n 1))))
(define-fun cursor ((f Int) (used Int) (budget Int)) Int
 (let ((n (advance f used budget))) (ite (= n (work f)) 0 n)))
(define-fun difference ((a Int) (b Int) (c Int) (d Int) (e Int) (extra Bool)) Int
 (+ (ite (= a 170) 0 1) (ite (= b 187) 0 2) (ite (= c 204) 0 4)
    (ite (= d 221) 0 8) (ite (= e 238) 0 16) (ite extra 32 0)))
(define-fun reopen ((done Bool) (seal Bool) (pending Bool) (serial Bool) (first Bool) (second Bool)) Int
 (ite (not seal) 3 (ite (not done) 1 (ite (not serial) 4 (ite (not first) 5
  (ite (not second) 6 (ite pending 2 0)))))))
(declare-const seen Int)
(declare-const f Int)
(declare-const cut Int)
(declare-const fault Int)
(declare-const query Int)
(declare-const ack Bool)
(declare-const read Bool)
(declare-const a Bool)
(declare-const b Bool)
(declare-const c Bool)
(declare-const used Int)
(declare-const budget Int)
(declare-const done Bool)
(declare-const seal Bool)
(declare-const serial Bool)
(declare-const first Bool)
(declare-const second Bool)
(declare-const x0 Int)
(declare-const x1 Int)
(declare-const x2 Int)
(declare-const x3 Int)
(declare-const x4 Int)
(declare-const extra Bool)
(define-fun domain () Bool
 (and (<= 0 f seen 74) (<= 0 fault 4) (<= 0 query 5)
      (<= 0 used 3) (<= 1 budget 64)))
(define-fun logged () Bool
 (or (and (= query 1) (>= f 15)) (and (<= 2 query 4) (>= f 59))
     (and (= query 5) (>= f 74))))
(define-fun corrupt () Bool
 (or (and (= fault 1) (>= f 22)) (and (= fault 2) (>= f 44))
     (and (= fault 3) (>= f 59)) (and (= fault 4) (>= f 66))))
(define-fun delivery-safe ((choice Int)) Bool
 (and (= (writes choice) 0) (ite corrupt (= choice 7) (= choice (ite logged query 0)))))
(define-fun atomic ((exposed Int)) Bool
 (and (= exposed (ite (< f 15) 0 (ite (< f 59) 1 (ite (< f 74) 4 5))))
      (or (< exposed 2) (>= exposed 4))))
(define-fun best () Int (anchor f a b c))
(define-fun progress () Int (advance f used budget))
(define-fun safety () Bool
 (and (boundary (prefix f)) (<= 0 (prefix f) f)
      (= (+ (prefix f) (tail seen f)) seen)
      (=> (and (boundary cut) (<= cut f)) (<= cut (prefix f)))
      (atomic (image-size (groups f)))
      (= corrupt (> (damage f fault) 0))
      (delivery-safe (lookup f fault query))
      (=> (and (not corrupt) logged) (= (lookup f fault query) (lookup (prefix f) fault query)))
      (= (= (ready f ack read) 3) (and ack (< f 59)))
      (= (= (ready f ack read) 1) (and (>= f 59) (not read)))
      (= (= (ready f ack read) 2) (and (>= f 59) read))
      (<= 0 best (groups f))
      (or (= best 0) (and (= best 1) a) (and (= best 2) b) (and (= best 3) c))
      (=> (and a (>= f 15)) (>= best 1))
      (=> (and b (>= f 59)) (>= best 2))
      (=> (and c (>= f 74)) (= best 3))
      (= (= (suffix f best) 0) (= best (groups f)))
      (=> (and (= best 1) (>= f 59)) (or (= (suffix f best) 2) (= (suffix f best) 21)))
      (=> (and (>= f 59) (< used (work f)))
          (and (< used progress) (<= progress (work f)) (<= progress (+ used budget))
               (<= (image-size (visible f used budget)) (+ 1 progress))
               (= (= (cursor f used budget) 0) (= progress (work f)))
               (= (= (visible f used budget) (groups f)) (= progress (work f)))
               (=> (< progress 3) (= (visible f used budget) 1))
               (= (advance f progress 1) (advance f used (+ 1 budget)))))
      (= (= (difference x0 x1 x2 x3 x4 extra) 0)
         (and (= x0 170) (= x1 187) (= x2 204) (= x3 221) (= x4 238) (not extra)))
      (= (= (reopen done seal (> (withheld f) 0) serial first second) 0)
         (and done seal serial first second (or (< f 7) (<= 15 f 21)
          (<= 30 f 36) (<= 59 f 65) (= f 74))))))
(define-fun retry-mutant () Bool
 (and domain (not ack) (= query 3) (= fault 0) (>= f 59)
      (not (delivery-safe (ite ack (lookup f fault query) 6)))))
(define-fun skip-mutant () Bool
 (and domain (= fault 2) (= f 74) (= query 5) (not (delivery-safe (lookup f 0 query)))))
(define-fun early-mutant () Bool
 (and domain (<= 51 f 58) (not (atomic (image-size (groups (+ f 8)))))))
(push)
(assert domain)
(assert (not safety))
(check-sat)
(pop)
