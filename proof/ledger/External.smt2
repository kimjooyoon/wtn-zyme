(set-logic QF_UFLIA)
(declare-sort Identity 0)
(declare-sort Guard 0)
(declare-fun tag (Identity) Int)
(declare-const buyer Identity)
(declare-const owner Identity)
(declare-const other-buyer Identity)
(declare-const p Int)
(declare-const has-owner Bool)
(declare-const has-price Bool)
(declare-const known Bool)
(declare-const listed Int)
(declare-const owned Int)
(declare-const outside Int)
(define-fun umax () Int 18446744073709551615)
(define-fun imax () Int 170141183460469231731687303715884105727)
(define-fun imin () Int (- 170141183460469231731687303715884105728))
(define-fun u64 ((a Int)) Bool (<= 0 a umax))
(define-fun i128 ((a Int)) Bool (<= imin a imax))
(define-fun bit ((condition Bool)) Int (ite condition 1 0))
(define-fun can-add ((a Int) (b Int)) Bool (and (u64 a) (<= 0 b (- umax a))))
(define-fun can-sum ((a Int) (b Int)) Bool
 (and (i128 a) (i128 b) (ite (< b 0) (>= a (- imin b)) (<= a (- imax b)))))
(define-fun summary ((l Int) (o Int) (e Int)) Bool
 (and (u64 l) (u64 o) (u64 e) (<= o l) (= e (- l o))))
(define-fun self () Bool (= owner buyer))
(define-fun share () Int (ite self p 0))
(define-fun direct () Int (ite (distinct owner buyer) p 0))
(define-fun readable () Bool (and known has-owner has-price (u64 p)))
(define-fun next-known () Bool
 (and readable (can-add listed p) (can-add owned share) (<= owned listed)))
(define-fun listed-next () Int (ite next-known (+ listed p) listed))
(define-fun owned-next () Int (ite next-known (+ owned share) owned))
(define-fun outside-next () Int (ite next-known (+ outside direct) outside))
(define-fun external-next () Int (- listed-next owned-next))
(define-fun fold-start () Bool (and known (= listed 0) (= owned 0) (= outside 0)))
(define-fun folded ((l Int) (o Int) (ok Bool)) Bool
 (and (= l listed-next) (= o owned-next) (= ok next-known)))
(define-fun fold-invariant () Bool (summary listed owned outside))
(declare-const met0 Bool)
(declare-const met1 Bool)
(declare-const known0 Bool)
(declare-const known1 Bool)
(declare-const l0 Int)
(declare-const l1 Int)
(declare-const o0 Int)
(declare-const o1 Int)
(define-fun e0 () Int (- l0 o0))
(define-fun e1 () Int (- l1 o1))
(define-fun both () Bool (and met0 met1))
(define-fun comparable () Bool
 (and both known0 known1 (= buyer other-buyer) (summary l0 o0 e0) (summary l1 o1 e1)))
(define-fun unresolved () Bool (and both (not comparable)))
(define-fun changed () Bool (or (distinct l0 l1) (distinct e0 e1)))
(define-fun affected () Bool (and comparable changed (or (> o0 0) (> o1 0))))
(define-fun ignored () Bool (not (or unresolved affected)))
(define-fun increase () Bool (and affected (> e1 e0)))
(define-fun decrease () Bool (and affected (< e1 e0)))
(define-fun equal-cost () Bool (and affected (= e1 e0)))
(define-fun saved () Int (- e0 e1))
(define-fun delta () Int (ite affected saved 0))
(declare-const cap0 Int)
(declare-const cap1 Int)
(declare-const guard0 Guard)
(declare-const guard1 Guard)
(declare-const prior-review Bool)
(define-fun reviewable () Bool (and comparable (u64 cap0) (u64 cap1)))
(define-fun stable () Bool (and (= cap0 cap1) (= guard0 guard1) (not changed)))
(define-fun decision () Int (ite reviewable (ite stable 2 1) 0))
(define-fun retained () Bool (and prior-review (= decision 2)))
(declare-const seen Int)
(declare-const skipped Int)
(declare-const unknown-count Int)
(declare-const count Int)
(declare-const up Int)
(declare-const down Int)
(declare-const flat Int)
(declare-const shown Int)
(declare-const before Int)
(declare-const after Int)
(declare-const net Int)
(declare-const healthy Bool)
(declare-fun full-index (Int) Int)
(declare-fun sample-index (Int) Int)
(declare-const i Int)
(declare-const j Int)
(define-fun limit () Int 50)
(define-fun prefix ((n Int)) Int (ite (< n limit) n limit))
(define-fun inside ((x Int) (n Int)) Bool (and (<= 0 x) (< x n)))
(define-fun partition ((n Int) (s Int) (u Int) (c Int) (a Int) (b Int) (f Int)) Bool
 (and (<= 0 s) (<= 0 u) (<= 0 a) (<= 0 b) (<= 0 f)
      (= n (+ s u c)) (= c (+ a b f))))
(define-fun counts () Bool (partition seen skipped unknown-count count up down flat))
(define-fun sampled () Bool (and counts (= shown (prefix count))))
(define-fun seen-next () Int (+ seen 1))
(define-fun skipped-next () Int (+ skipped (bit ignored)))
(define-fun unknown-next () Int (+ unknown-count (bit unresolved)))
(define-fun count-next () Int (+ count (bit affected)))
(define-fun up-next () Int (+ up (bit increase)))
(define-fun down-next () Int (+ down (bit decrease)))
(define-fun flat-next () Int (+ flat (bit equal-cost)))
(define-fun take () Bool (and affected (< shown limit)))
(define-fun shown-next () Int (+ shown (bit take)))
(define-fun full-next ((r Int)) Int (ite (and affected (= r count)) seen (full-index r)))
(define-fun sample-next ((r Int)) Int (ite (and take (= r shown)) seen (sample-index r)))
(define-fun matches ((r Int)) Bool
 (=> (inside r shown) (and (= (sample-index r) (full-index r)) (inside (sample-index r) seen))))
(define-fun before-next () Int (+ before (ite affected e0 0)))
(define-fun after-next () Int (+ after (ite affected e1 0)))
(define-fun healthy-next () Bool (and healthy (can-sum net delta)))
(define-fun net-next () Int (ite healthy-next (+ net delta) net))
(define-fun exact ((ok Bool) (a Int) (b Int) (total Int)) Bool
 (and (<= 0 a) (<= 0 b) (i128 total) (=> ok (= total (- a b)))))
(define-fun reportable () Bool (and healthy-next (= unknown-next 0)))
(define-fun initial () Bool
 (and (= seen 0) (= skipped 0) (= unknown-count 0) (= count 0)
      (= up 0) (= down 0) (= flat 0) (= shown 0)
      (= before 0) (= after 0) (= net 0) healthy))
(define-fun pair ((a Int) (b Int) (c Int) (d Int)) Bool
 (and comparable (= l0 a) (= o0 b) (= l1 c) (= o1 d)))
(define-fun collision ((a Identity) (b Identity)) Bool
 (and (distinct a b) (= (tag a) 17) (= (tag b) 17)))
(define-fun filled ((n Int)) Bool
 (and sampled (= count n) (= flat n) (= seen n) (= before n) (= after n) (= net 0) healthy))
(define-fun edge ((positive Bool)) Bool
 (and sampled healthy (= seen 9223372036854775809) (= count seen) (= flat 0)
      (= down (ite positive count 0)) (= before (ite positive imax 0))
      (= after (ite positive 0 (- imin))) (= net (ite positive imax imin))))

(define-fun fold-base () Bool
 (=> fold-start (and fold-invariant (= (- listed owned) 0))))
(push) (assert (not fold-base)) (check-sat) (pop)
(define-fun checked-u64 () Bool
 (= (can-add listed p) (and (u64 listed) (u64 p) (u64 (+ listed p)))))
(push) (assert (not checked-u64)) (check-sat) (pop)
(define-fun fold-step () Bool
 (=> fold-invariant
     (and (summary listed-next owned-next outside-next) (= external-next outside-next)
          (= next-known (and readable (u64 (+ listed p)))))))
(push) (assert (not fold-step)) (check-sat) (pop)
(define-fun owner-partition () Bool
 (=> (and fold-invariant next-known)
     (and (= (+ share direct) p) (= (- listed-next listed) p)
          (ite (= owner buyer)
               (and (= owned-next (+ owned p)) (= external-next outside))
               (and (= owned-next owned) (= external-next (+ outside p))))
          (can-add outside direct))))
(push) (assert (not owner-partition)) (check-sat) (pop)
(define-fun tag-independence () Bool
 (=> (and fold-invariant next-known (distinct owner buyer)
          (= (tag owner) (tag buyer)) (<= 0 (tag buyer) 65535))
     (and (= owned-next owned) (= external-next (+ outside p)))))
(push) (assert (not tag-independence)) (check-sat) (pop)
(define-fun unknown-sticks () Bool
 (=> (or (not known) (not has-owner) (not has-price) (not (u64 p)) (> (+ listed p) umax))
     (and (not next-known) (= listed-next listed) (= owned-next owned) (= outside-next outside))))
(push) (assert (not unknown-sticks)) (check-sat) (pop)
(define-fun unresolved-stops () Bool
 (=> (and both (or (not known0) (not known1) (distinct buyer other-buyer)
                   (not (summary l0 o0 e0)) (not (summary l1 o1 e1))))
     (and unresolved (not affected) (= delta 0) (= decision 0) (not retained))))
(push) (assert (not unresolved-stops)) (check-sat) (pop)
(define-fun missing-product () Bool
 (=> (and (or (not has-owner) (not has-price) (not next-known))
          (or (folded l0 o0 known0) (folded l1 o1 known1)))
     (and (not comparable) (not retained) (= decision 0)
          (=> (and counts both) (not reportable)))))
(push) (assert (not missing-product)) (check-sat) (pop)
(define-fun summary-identity () Bool
 (=> comparable
     (and (= saved (- (- l0 l1) (- o0 o1))) (<= (- umax) saved umax)
          (= changed (or (distinct l0 l1) (distinct o0 o1))))))
(push) (assert (not summary-identity)) (check-sat) (pop)
(define-fun review-gate () Bool
 (and (<= 0 decision 2) (=> retained prior-review)
      (=> (or (not reviewable) (not stable)) (not retained))
      (=> (and reviewable (= cap0 cap1) (or changed (distinct guard0 guard1)))
          (= decision 1))))
(push) (assert (not review-gate)) (check-sat) (pop)
(define-fun selection () Bool
 (= affected
    (and met0 met1 known0 known1 (= buyer other-buyer) (<= 0 o0 l0 umax) (<= 0 o1 l1 umax)
         (or (distinct l0 l1) (distinct (- l0 o0) (- l1 o1))) (or (> o0 0) (> o1 0)))))
(push) (assert (not selection)) (check-sat) (pop)
(define-fun sign-classification () Bool
 (and (= increase (< delta 0)) (= decrease (> delta 0))
      (= equal-cost (and affected (= delta 0)))
      (=> equal-cost (and (distinct l0 l1) (distinct o0 o1)))
      (<= (- umax) delta umax) (i128 delta)))
(push) (assert (not sign-classification)) (check-sat) (pop)
(define-fun disjoint () Bool
 (and (= (+ (bit increase) (bit decrease) (bit equal-cost)) (bit affected))
      (= (+ (bit ignored) (bit unresolved) (bit affected)) 1)))
(push) (assert (not disjoint)) (check-sat) (pop)
(define-fun rollup-base () Bool
 (=> initial
     (and counts sampled (matches i) (exact healthy before after net) (= (- before after) 0))))
(push) (assert (not rollup-base)) (check-sat) (pop)
(define-fun rollup-step () Bool
 (=> counts
     (and (partition seen-next skipped-next unknown-next count-next up-next down-next flat-next)
          (<= 0 count-next seen-next) (<= 0 unknown-next seen-next))))
(push) (assert (not rollup-step)) (check-sat) (pop)
(define-fun checked-i128 () Bool
 (= (can-sum net p) (and (i128 net) (i128 p) (i128 (+ net p)))))
(push) (assert (not checked-i128)) (check-sat) (pop)
(define-fun net-step () Bool
 (=> (exact healthy before after net)
     (and (exact healthy-next before-next after-next net-next)
          (= (- before-next after-next) (+ (- before after) delta))
          (=> reportable (= net-next (- before-next after-next))))))
(push) (assert (not net-step)) (check-sat) (pop)
(define-fun overflow-latches () Bool
 (=> (or (not healthy) (not (i128 (+ net delta))))
     (and (not healthy-next) (= net-next net) (not reportable))))
(push) (assert (not overflow-latches)) (check-sat) (pop)
(define-fun unknown-latches () Bool
 (=> (and counts (or unresolved (> unknown-count 0))) (not reportable)))
(push) (assert (not unknown-latches)) (check-sat) (pop)
(define-fun sample-count () Bool
 (=> sampled
     (and (= shown-next (prefix count-next)) (<= 0 shown-next limit)
          (= (< shown-next count-next) (> count-next limit))
          (= take (and affected (< count 50))))))
(push) (assert (not sample-count)) (check-sat) (pop)
(define-fun sample-step () Bool
 (=> (and sampled (matches i) (inside i shown-next))
     (and (inside (sample-next i) seen-next) (= (sample-next i) (full-next i))
          (=> (inside i shown) (= (sample-next i) (sample-index i))))))
(push) (assert (not sample-step)) (check-sat) (pop)
(define-fun sample-order () Bool
 (=> (and sampled (matches i) (matches j) (inside i shown-next) (inside j shown-next)
          (< i j) (=> (inside j shown) (< (sample-index i) (sample-index j))))
     (< (sample-next i) (sample-next j))))
(push) (assert (not sample-order)) (check-sat) (pop)
(define-fun truncated-step () Bool
 (=> (and sampled (>= count 50) affected)
     (and (not take) (= shown-next 50) (= (sample-next i) (sample-index i))
          (= count-next (+ count 1)) (= (full-next count) seen)
          (=> healthy-next (= net-next (+ net (- e0 e1)))))))
(push) (assert (not truncated-step)) (check-sat) (pop)
(define-fun same-rollup-without-samples () Bool
 (=> (and sampled healthy-next)
     (and (= net-next (+ net (ite affected e0 0) (- (ite affected e1 0))))
          (= up-next (+ up (bit (and affected (< e0 e1)))))
          (= down-next (+ down (bit (and affected (> e0 e1)))))
          (= flat-next (+ flat (bit (and affected (= e0 e1))))))))
(push) (assert (not same-rollup-without-samples)) (check-sat) (pop)
(define-fun bounds () Bool
 (and (can-add 0 umax) (can-add umax 0) (not (can-add umax 1))
      (can-sum (- imax umax) umax) (can-sum (+ imin umax) (- umax))
      (not (can-sum imax 1)) (not (can-sum imin (- 1)))
      (= (prefix 49) 49) (= (prefix 50) 50) (= (prefix 51) 50)))
(push) (assert (not bounds)) (check-sat) (pop)
(define-fun folded-external () Bool
 (=> (and fold-invariant next-known)
     (and (=> (folded l0 o0 known0) (= e0 (+ outside (ite self 0 p))))
          (=> (folded l1 o1 known1) (= e1 (+ outside (ite self 0 p)))))))
(push) (assert (not folded-external)) (check-sat) (pop)
(define-fun exact-report-gate () Bool
 (=> (and counts (exact healthy before after net))
     (= reportable
        (and healthy (i128 (+ net delta)) (= unknown-count 0) (not unresolved)))))
(push) (assert (not exact-report-gate)) (check-sat) (pop)
(define-fun irrelevant-row () Bool
 (=> (and sampled (not both))
     (and ignored (= unknown-next unknown-count) (= skipped-next (+ skipped 1))
          (= count-next count) (= net-next net) (= shown-next shown)
          (= (sample-next i) (sample-index i)) (= decision 0))))
(push) (assert (not irrelevant-row)) (check-sat) (pop)
(define-fun guard-stability () Bool
 (=> (and comparable (u64 cap0) (= cap0 cap1))
     (and (= (= decision 1) (or (distinct guard0 guard1) (distinct l0 l1) (distinct e0 e1)))
          (= retained (and prior-review (not changed) (= guard0 guard1))))))
(push) (assert (not guard-stability)) (check-sat) (pop)

(define-fun mutant-listed-saving () Bool
 (and initial (pair 100 80 90 10) (= (- l0 l1) 10) (= saved (- 60))
      increase (= up-next 1) (= net-next (- 60)) reportable))
(push) (assert mutant-listed-saving) (check-sat) (pop)
(define-fun mutant-unchanged-listing () Bool
 (and initial (pair 100 80 100 10) (= l0 l1) (= saved (- 70))
      increase (= count-next 1) (= net-next (- 70)) reportable))
(push) (assert mutant-unchanged-listing) (check-sat) (pop)
(define-fun mutant-listed-increase () Bool
 (and initial (pair 90 10 100 80) (= (- l0 l1) (- 10)) (= saved 60)
      decrease (= down-next 1) (= net-next 60) reportable))
(push) (assert mutant-listed-increase) (check-sat) (pop)
(define-fun mutant-miss-equal () Bool
 (and initial (pair 100 80 90 70) (distinct l0 l1) (= e0 e1)
      (= flat-next 1) (= count-next 1) (= net-next 0)))
(push) (assert mutant-miss-equal) (check-sat) (pop)
(define-fun mutant-ignore-ownership () Bool
 (and initial (pair 100 0 80 0) (> saved 0) ignored (= count-next 0) (= net-next 0)))
(push) (assert mutant-ignore-ownership) (check-sat) (pop)
(define-fun mutant-both-own-required () Bool
 (and initial (pair 4 3 5 0) increase (= net-next (- 4)) (= count-next 1)))
(push) (assert mutant-both-own-required) (check-sat) (pop)
(define-fun mutant-unchanged-owned () Bool
 (and initial (pair 9 1 9 1) (> o0 0) ignored (= count-next 0)))
(push) (assert mutant-unchanged-owned) (check-sat) (pop)
(define-fun mutant-one-sided () Bool
 (and initial met0 (not met1) known0 known1 (= l0 8) (= o0 3) (= l1 0) (= o1 0)
      (> saved 0) ignored (= count-next 0) (= unknown-next 0)))
(push) (assert mutant-one-sided) (check-sat) (pop)
(define-fun mutant-short-owner () Bool
 (and fold-start has-owner has-price (= p 7) (collision buyer owner)
      next-known (= owned-next 0) (= external-next 7) (distinct external-next (- listed-next p))))
(push) (assert mutant-short-owner) (check-sat) (pop)
(define-fun mutant-merge-buyers () Bool
 (and initial both known0 known1 (collision buyer other-buyer)
      (= l0 100) (= o0 80) (= l1 90) (= o1 10) changed
      (= count-next 0) (= unknown-next 1) (not reportable) (= decision 0)))
(push) (assert mutant-merge-buyers) (check-sat) (pop)
(define-fun mutant-infer-missing-owner () Bool
 (and fold-start has-price (not has-owner) (= p 0) self
      (folded l1 o1 known1) both known0 (not known1) (= decision 0)))
(push) (assert mutant-infer-missing-owner) (check-sat) (pop)
(define-fun mutant-free-if-unpriced () Bool
 (and fold-start (not has-price) has-owner (= p 0) (distinct owner buyer)
      (folded l0 o0 known0) both known1 (not known0) (= decision 0)))
(push) (assert mutant-free-if-unpriced) (check-sat) (pop)
(define-fun mutant-negative-amount () Bool
 (and known has-price has-owner (= p (- 1)) (= listed 5) (= owned 0) (= outside 5)
      (u64 (+ listed p)) (not next-known) (= listed-next 5)))
(push) (assert mutant-negative-amount) (check-sat) (pop)
(define-fun mutant-wrapped-listed () Bool
 (and known has-owner has-price (= listed umax) (= owned 0) (= outside umax) (= p 1)
      (u64 (- (+ listed p) 18446744073709551616)) (not next-known) (= listed-next umax)))
(push) (assert mutant-wrapped-listed) (check-sat) (pop)
(define-fun mutant-reject-max () Bool
 (and fold-start has-owner has-price (= p umax) (distinct owner buyer)
      next-known (= external-next umax)))
(push) (assert mutant-reject-max) (check-sat) (pop)
(define-fun mutant-signed-narrowing () Bool
 (and initial (pair umax 0 1 1) (= net-next umax) (> net-next 9223372036854775807)))
(push) (assert mutant-signed-narrowing) (check-sat) (pop)
(define-fun mutant-i128-upper () Bool
 (and (edge true) (pair 2 1 1 1) (= delta 1) (> (+ net delta) imax)
      (not healthy-next) (= net-next imax) (not reportable)))
(push) (assert mutant-i128-upper) (check-sat) (pop)
(define-fun mutant-i128-lower () Bool
 (and (edge false) (pair 1 1 2 1) (= delta (- 1)) (< (+ net delta) imin)
      (not healthy-next) (= net-next imin) (not reportable)))
(push) (assert mutant-i128-lower) (check-sat) (pop)
(define-fun mutant-drop-fiftieth () Bool
 (and (filled 49) (pair 5 2 4 2) take (= shown-next 50)
      (= (sample-next 49) 49) (= net-next 1)))
(push) (assert mutant-drop-fiftieth) (check-sat) (pop)
(define-fun mutant-sample-only-net () Bool
 (and (filled 50) (pair 100 80 90 10) (= shown-next 50) (= count-next 51)
      (= up-next 1) (= net-next (- 60)) (distinct (+ net (ite take saved 0)) net-next)))
(push) (assert mutant-sample-only-net) (check-sat) (pop)
(define-fun mutant-overwrite-sample () Bool
 (and (filled 50) (pair 90 10 100 80) (= (sample-index 0) 0)
      (= (sample-next 0) 0) (distinct (sample-next 0) seen) (= net-next 60)))
(push) (assert mutant-overwrite-sample) (check-sat) (pop)
(define-fun mutant-ignore-unknown-tail () Bool
 (and (filled 50) both known0 (not known1) (= unknown-next 1)
      (= count-next 50) (= shown-next 50) (not reportable)))
(push) (assert mutant-ignore-unknown-tail) (check-sat) (pop)
(define-fun mutant-cap-as-guard () Bool
 (and (pair 7 2 7 2) (= cap0 10) (= cap0 cap1) (distinct guard0 guard1)
      prior-review (= decision 1) (not retained)))
(push) (assert mutant-cap-as-guard) (check-sat) (pop)
(define-fun mutant-mint-review () Bool
 (and (pair 100 80 100 10) (= cap0 100) (= cap0 cap1) (= guard0 guard1)
      (not prior-review) (<= e1 cap1) (= decision 1) (not retained)))
(push) (assert mutant-mint-review) (check-sat) (pop)
(define-fun mutant-implicit-approval () Bool
 (and (pair 7 2 7 2) (= cap0 10) (= cap0 cap1) (= guard0 guard1)
      (not prior-review) (= decision 2) (not retained)))
(push) (assert mutant-implicit-approval) (check-sat) (pop)
(define-fun mutant-price-as-ownership () Bool
 (and fold-start (not has-owner) has-price (= p 12) (distinct owner buyer)
      (= direct 12) (= outside-next 0) (not next-known)))
(push) (assert mutant-price-as-ownership) (check-sat) (pop)
(define-fun mutant-sticky-overflow () Bool
 (and (not healthy) (= net imax) (pair 1 1 2 1) (can-sum net delta)
      (= net-next imax) (not reportable)))
(push) (assert mutant-sticky-overflow) (check-sat) (pop)
(define-fun mutant-reject-zero () Bool
 (and fold-start has-price has-owner (= p 0) next-known (= external-next 0)))
(push) (assert mutant-reject-zero) (check-sat) (pop)
