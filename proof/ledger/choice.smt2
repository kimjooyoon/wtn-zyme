(set-logic QF_LIA)

(declare-const pairs Int)
(declare-const before-samples Int)
(declare-const after-samples Int)
(declare-const before-observed Int)
(declare-const after-observed Int)
(declare-const before-errors Int)
(declare-const after-errors Int)
(declare-const before-calls Int)
(declare-const after-calls Int)
(declare-const before-input-bytes Int)
(declare-const after-input-bytes Int)
(declare-const before-cold Bool)
(declare-const after-cold Bool)
(declare-const same-task Bool)
(declare-const same-work Bool)
(declare-const same-replies Bool)
(declare-const same-ledger Bool)
(declare-const alternating Bool)

(define-fun matched () Bool
  (and (= pairs 31)
       (= before-samples pairs) (= after-samples pairs)
       (<= 0 before-observed) (= before-observed after-observed)
       (= before-errors 0) (= after-errors 0)
       (<= 0 before-calls) (= before-calls after-calls)
       (<= 0 before-input-bytes) (= before-input-bytes after-input-bytes)
       before-cold after-cold same-task same-work same-replies same-ledger alternating))

(declare-const before-ns-min Int)
(declare-const before-ns-max Int)
(declare-const after-ns-min Int)
(declare-const after-ns-max Int)
(declare-const before-rss-bytes-min Int)
(declare-const before-rss-bytes-max Int)
(declare-const after-rss-bytes-min Int)
(declare-const after-rss-bytes-max Int)

(define-fun stable ((lo Int) (hi Int)) Bool
  (and (< 0 lo) (<= lo hi) (<= (* 100 (- hi lo)) (* 3 lo))))

(define-fun eligible () Bool
  (and matched
       (stable before-ns-min before-ns-max)
       (stable after-ns-min after-ns-max)
       (stable before-rss-bytes-min before-rss-bytes-max)
       (stable after-rss-bytes-min after-rss-bytes-max)))

(define-fun drop-over-three ((before Int) (after Int)) Bool
  (> (* 100 (- before after)) (* 3 before)))

(define-fun improved () Bool
  (or (drop-over-three before-ns-min after-ns-max)
      (drop-over-three before-rss-bytes-min after-rss-bytes-max)))

(define-fun promote () Bool
  (and eligible improved
       (<= after-ns-max before-ns-min)
       (<= after-rss-bytes-max before-rss-bytes-min)))

(define-fun thousand () Bool
  (and promote
       (<= (* 1000 after-ns-max) before-ns-min)
       (<= (* 1000 after-rss-bytes-max) before-rss-bytes-min)))

(declare-const before-ns Int)
(declare-const after-ns Int)
(declare-const before-rss-bytes Int)
(declare-const after-rss-bytes Int)

(define-fun within ((lo Int) (sample Int) (hi Int)) Bool
  (and (<= lo sample) (<= sample hi)))

(assert (within before-ns-min before-ns before-ns-max))
(assert (within after-ns-min after-ns after-ns-max))
(assert (within before-rss-bytes-min before-rss-bytes before-rss-bytes-max))
(assert (within after-rss-bytes-min after-rss-bytes after-rss-bytes-max))

(push 1)
(assert promote)
(assert (or (> after-ns before-ns)
            (> after-rss-bytes before-rss-bytes)
            (and (>= (* 100 after-ns) (* 97 before-ns))
                 (>= (* 100 after-rss-bytes) (* 97 before-rss-bytes)))))
(check-sat)
(pop 1)

(push 1)
(assert thousand)
(assert (or (> (* 1000 after-ns) before-ns)
            (> (* 1000 after-rss-bytes) before-rss-bytes)))
(check-sat)
(pop 1)

(push 1)
(assert (and eligible improved
             (>= after-ns-max before-ns-min)
             (<= after-rss-bytes-max before-rss-bytes-min)))
(assert (= after-ns-min before-ns-min))
(assert (= (* 100 after-ns-max) (* 103 after-ns-min)))
(assert (> after-ns before-ns))
(assert (not promote))
(check-sat)
(pop 1)

(push 1)
(assert (and promote
             (<= (* 1000 after-ns-max) before-ns-min)
             (>= (* 1000 after-rss-bytes-max) before-rss-bytes-min)))
(assert (= after-rss-bytes-max before-rss-bytes-min))
(assert (> (* 1000 after-rss-bytes) before-rss-bytes))
(assert (not thousand))
(check-sat)
(pop 1)

(push 1)
(assert thousand)
(assert (= (* 1000 after-ns) before-ns))
(assert (= (* 1000 after-rss-bytes) before-rss-bytes))
(assert (= (* 100 after-rss-bytes-max) (* 103 after-rss-bytes-min)))
(assert (< 0 before-observed))
(assert (< 0 before-calls))
(assert (< 0 before-input-bytes))
(check-sat)
(pop 1)
