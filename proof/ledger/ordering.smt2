(set-logic QF_LIA)

(define-fun wtn () Int 0)
(define-fun arm-a () Int 1)
(define-fun arm-b () Int 2)

(declare-const eligible-a Bool)
(declare-const eligible-b Bool)
(declare-const p95-ns-a Int)
(declare-const p95-ns-b Int)
(declare-const worst-peak-a Int)
(declare-const worst-peak-b Int)
(declare-const mode-a Int)
(declare-const mode-b Int)
(declare-const pass-a Bool)
(declare-const pass-b Bool)
(declare-const alternate-pass-a Bool)
(declare-const alternate-pass-b Bool)

(assert (=> eligible-a (and (> p95-ns-a 0) (> worst-peak-a 0) (>= mode-a 0))))
(assert (=> eligible-b (and (> p95-ns-b 0) (> worst-peak-b 0) (>= mode-b 0))))

(define-fun rank ((a Bool) (b Bool) (na Int) (nb Int)
                  (pa Int) (pb Int) (ma Int) (mb Int)) Int
  (ite (not a) (ite b arm-b wtn)
  (ite (not b) arm-a
  (ite (< na nb) arm-a
  (ite (> na nb) arm-b
  (ite (< pa pb) arm-a
  (ite (> pa pb) arm-b
  (ite (< ma mb) arm-a
  (ite (> ma mb) arm-b wtn)))))))))

(define-fun training ((a Bool) (b Bool)) Int
  (rank a b p95-ns-a p95-ns-b worst-peak-a worst-peak-b mode-a mode-b))

(define-fun winner () Int (training eligible-a eligible-b))

(define-fun precedes ((n Int) (p Int) (m Int) (n2 Int) (p2 Int) (m2 Int)) Bool
  (or (< n n2)
      (and (= n n2) (< p p2))
      (and (= n n2) (= p p2) (< m m2))))

(define-fun best-a () Bool
  (and eligible-a
       (or (not eligible-b)
           (precedes p95-ns-a worst-peak-a mode-a p95-ns-b worst-peak-b mode-b))))

(define-fun best-b () Bool
  (and eligible-b
       (or (not eligible-a)
           (precedes p95-ns-b worst-peak-b mode-b p95-ns-a worst-peak-a mode-a))))

(define-fun result ((a Bool) (b Bool)) Int
  (ite (and (= winner arm-a) a) arm-a
  (ite (and (= winner arm-b) b) arm-b wtn)))

(define-fun winner-passed ((a Bool) (b Bool)) Bool
  (or (and best-a a) (and best-b b)))

(define-fun selected () Int (result pass-a pass-b))
(define-fun alternate () Int (result alternate-pass-a alternate-pass-b))

(push 1)
(assert (not (and (= (= winner arm-a) best-a)
                  (= (= winner arm-b) best-b)
                  (= (= winner wtn) (not (or best-a best-b))))))
(check-sat)
(pop 1)

(push 1)
(assert (or (and (= selected arm-a) (not (and eligible-a pass-a)))
            (and (= selected arm-b) (not (and eligible-b pass-b)))
            (distinct selected (ite (winner-passed pass-a pass-b) winner wtn))
            (distinct alternate (ite (winner-passed alternate-pass-a alternate-pass-b) winner wtn))
            (and (distinct selected wtn) (distinct alternate wtn)
                 (distinct selected alternate))
            (and (= (winner-passed pass-a pass-b)
                    (winner-passed alternate-pass-a alternate-pass-b))
                 (distinct selected alternate))))
(check-sat)
(pop 1)

(define-fun ignore-failure () Int winner)
(define-fun rerank-on-holdout () Int
  (training (and eligible-a pass-a) (and eligible-b pass-b)))

(push 1)
(assert (and eligible-a eligible-b (not pass-a) pass-b))
(assert (and (= p95-ns-a 100) (= p95-ns-b 101)
             (= worst-peak-a 4096) (= worst-peak-b 2048)
             (= mode-a 1) (= mode-b 2)))
(assert (and (= selected wtn)
             (= ignore-failure arm-a)
             (= rerank-on-holdout arm-b)))
(check-sat)
(pop 1)

(define-fun dispatch-first-tie () Int
  (ite (and eligible-a pass-a (= p95-ns-a p95-ns-b)
            (= worst-peak-a worst-peak-b)) arm-a selected))

(push 1)
(assert (and eligible-a eligible-b pass-a pass-b))
(assert (and (= p95-ns-a p95-ns-b) (= worst-peak-a worst-peak-b) (> mode-a mode-b)))
(assert (and (= dispatch-first-tie arm-a) (= selected arm-b)))
(assert (= (rank true true p95-ns-a p95-ns-b worst-peak-a worst-peak-b mode-a mode-a) wtn))
(check-sat)
(pop 1)

(push 1)
(assert (and eligible-a eligible-b pass-a pass-b))
(assert (and (= p95-ns-a p95-ns-b) (< worst-peak-a worst-peak-b) (> mode-a mode-b)))
(assert (and (= winner arm-a) (= selected arm-a)))
(assert (and alternate-pass-a (not alternate-pass-b) (= alternate arm-a)))
(assert (and (= (training false true) arm-b) (= (training false false) wtn)))
(check-sat)
(pop 1)
