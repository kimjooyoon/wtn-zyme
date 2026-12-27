(set-logic QF_UFLIA)
(declare-sort Task 0)
(declare-sort Arguments 0)
(declare-sort DataArray 0)
(declare-fun name (Int) Task)
(declare-fun args (Int) Arguments)
(declare-fun data52 (Task Arguments) DataArray)
(declare-fun data-bytes (DataArray) Int)
(declare-fun pair-bytes (Task Arguments) Int)
(define-fun row-bytes ((i Int)) Int (pair-bytes (name i) (args i)))
(declare-fun shape (Int) Bool)
(declare-fun authority (Int) Int)
(declare-fun host-permission (Int) Bool)
(declare-fun uses-ref (Int) Bool)
(declare-fun known (Task) Bool)
(declare-fun effects (Task Arguments) Int)
(declare-fun retains (Task Arguments) Bool)
(declare-fun complete (Task Arguments) Bool)
(declare-fun slot (Int) Int)
(declare-fun owner (Int) Int)
(declare-fun origin (Int) Int)
(declare-fun cache (Int) DataArray)
(declare-fun head (Arguments) Int)
(declare-fun tail (Arguments) Int)
(declare-fun first-element (DataArray) DataArray)
(declare-const n Int)
(declare-const k Int)
(declare-const u Int)
(declare-const j Int)
(declare-const t Int)
(declare-const rep Int)
(declare-const batch Int)
(declare-const foreign Int)
(declare-const live Bool)
(declare-const input Int)
(declare-const output Int)
(declare-const prior-input Int)
(declare-const prior-output Int)
(declare-const size Int)
(declare-const extra Int)
(declare-const used Int)
(declare-const writes Int)
(declare-const refs Int)
(define-fun limit () Int 262144)
(define-fun valid-count ((count Int)) Bool (<= 1 count 512))
(define-fun inside ((i Int) (count Int)) Bool (and (<= 0 i) (< i count)))
(define-fun step () Bool (and (valid-count n) (inside k n)))
(define-fun counts ((rows Int) (distinct-rows Int)) Bool
 (and (<= 0 distinct-rows rows 512) (= (= rows 0) (= distinct-rows 0))))
(define-fun bit ((b Bool)) Int (ite b 1 0))
(define-fun plain ((i Int)) Bool
 (and (= (authority i) 0) (not (host-permission i)) (not (uses-ref i))))
(define-fun permitted ((i Int)) Bool
 (and (shape i) (known (name i)) (plain i) (= (effects (name i) (args i)) 0)
      (not (retains (name i) (args i)))))
(define-fun accepted ((i Int)) Bool
 (and (permitted i) (complete (name i) (args i))))
(define-fun whole ((i Int)) DataArray (data52 (name i) (args i)))
(define-fun same ((a Int) (b Int)) Bool
 (and (plain a) (plain b) (= (name a) (name b)) (= (args a) (args b))))
(define-fun hit ((source Int) (i Int)) Bool
 (and (= source batch) (inside i k) (accepted i) (permitted k) (same i k)))
(define-fun found ((scanned Int) (candidate Int) (witness Int)) Bool
 (and (or (= candidate (- 1)) (and (inside candidate scanned) (hit batch candidate)))
      (=> (and (inside witness scanned) (hit batch witness)) (<= 0 candidate witness))))
(define-fun scan-next () Int (ite (and (= rep (- 1)) (hit batch t)) t rep))
(define-fun fresh () Bool (= rep (- 1)))
(define-fun unique-next () Int (+ u (bit fresh)))
(define-fun row-slot () Int (ite fresh u (slot rep)))
(define-fun slot-next ((i Int)) Int (ite (= i k) row-slot (slot i)))
(define-fun owner-next ((s Int)) Int (ite (and fresh (= s u)) batch (owner s)))
(define-fun origin-next ((s Int)) Int (ite (and fresh (= s u)) k (origin s)))
(define-fun occupied ((s Int)) Bool
 (=> (inside s u) (and (inside (origin s) k) (= (slot (origin s)) s))))
(define-fun cache-next ((s Int)) DataArray
 (ite (and fresh (= s u)) (whole k) (cache s)))
(define-fun result ((i Int)) DataArray (cache-next (slot-next i)))
(define-fun stored ((i Int)) Bool
 (=> (inside i k)
     (and (accepted i) (inside (slot i) u) (= (owner (slot i)) batch)
          (= (cache (slot i)) (whole i)))))
(define-fun prefix-pair ((a Int) (b Int)) Bool
 (=> (and (inside a k) (inside b k)) (= (= (slot a) (slot b)) (same a b))))
(define-fun prefix () Bool
 (and step (counts k u) (found k rep j) (stored rep) (stored j) (prefix-pair rep j)))
(define-fun ready () Bool (and prefix (accepted k)))
(define-fun digits ((x Int)) Int (ite (< x 10) 1 (ite (< x 100) 2 3)))
(define-fun header ((x Int)) Int (+ 8 (digits x)))
(define-fun comma () Int (ite (= k 0) 0 1))
(define-fun overhead () Int (+ comma (- (digits unique-next) (digits u))))
(define-fun fits ((acc Int) (pad Int) (cost Int)) Bool
 (and (<= 0 acc limit) (<= 0 pad (- limit acc)) (<= 2 cost (- (- limit acc) pad))))
(define-fun checked-add ((acc Int) (pad Int) (cost Int)) Int
 (ite (fits acc pad cost) (+ acc pad cost) acc))
(define-fun input-ok () Bool (fits input comma (row-bytes k)))
(define-fun cost () Int (data-bytes (result k)))
(define-fun output-ok () Bool (fits output overhead cost))
(define-fun evaluated () Bool (and live step input-ok (permitted k) fresh))
(define-fun next-writes () Int (+ writes (ite evaluated (effects (name k) (args k)) 0)))
(define-fun next-refs () Int (+ refs (bit (and evaluated (retains (name k) (args k))))))
(define-fun proceed () Bool (and live step (accepted k) input-ok output-ok))
(define-fun input-next () Int (ite proceed (checked-add input comma (row-bytes k)) input))
(define-fun output-next () Int (ite proceed (checked-add output overhead cost) output))
(define-fun expose ((seen Int) (ok Bool)) Bool (and (valid-count n) (= seen n) ok))
(define-fun code ((seen Int) (ok Bool)) Int (ite (expose seen ok) 71 (- 1)))
(define-fun visible ((seen Int) (ok Bool)) Int (ite (expose seen ok) seen 0))
(define-fun reported ((seen Int) (ok Bool) (unique Int)) Int
 (ite (expose seen ok) unique 0))
(define-fun withheld ((seen Int) (ok Bool) (unique Int)) Bool
 (and (= (code seen ok) (- 1)) (= (visible seen ok) 0) (= (reported seen ok unique) 0)))
(define-fun serial ((rows Int) (distinct-rows Int) (in-size Int) (out-size Int)
                    (in-items Int) (out-items Int)) Bool
 (let ((separators (ite (= rows 0) 0 (- rows 1))))
  (and (counts rows distinct-rows) (<= 2 in-size limit) (<= 9 out-size limit)
       (<= 0 in-items) (<= 0 out-items)
       (= in-size (+ 2 in-items separators))
       (= out-size (+ (header distinct-rows) out-items separators)))))
(define-fun start () Bool
 (and (valid-count n) live (= k 0) (= u 0) (= rep (- 1)) (= input 2) (= output 9)
      (= writes 0) (= refs 0)))
(define-fun hidden () Bool (withheld (+ k 1) proceed unique-next))
(define-fun inert () Bool
 (and (not proceed) hidden (= input-next input) (= output-next output)))
(define-fun passes ((i Int)) Bool (=> (inside i k) (accepted i)))
(define-fun final-repeat () Bool
 (and (= n 512) (= k 511) (= u 1) (= j 0) (= rep 0) ready live
      (= (row-bytes 0) 12) (= input (+ 2 (* 511 12) 510))
      (<= 2 cost) (= output (+ 9 (* 511 cost) 510)) (<= output limit)))
(define-fun pair-case () Bool
 (and (= n 2) (= k 1) (= j 0) (= u 1) (= (slot 0) 0) ready live
      (= input 14) (= (row-bytes 0) 12) (= (row-bytes 1) 12)
      (<= 2 (data-bytes (whole 0))) (= output (+ 9 (data-bytes (whole 0)))) (<= output limit)))
(define-fun repeat-case () Bool
 (and pair-case (= rep 0) (= (name 0) (name 1)) (= (args 0) (args 1))))
(define-fun new-case () Bool
 (and pair-case (= rep (- 1)) (not (same 0 1)) proceed))

(define-fun empty-prefix () Bool
 (=> start
     (and prefix (stored j) (occupied t) (prefix-pair j t) (serial k u input output 0 0)
          (withheld k live u) fresh (not (hit batch j)))))
(push) (assert (not empty-prefix)) (check-sat) (pop)
(define-fun scan-base () Bool
 (found 0 (- 1) j))
(push) (assert (not scan-base)) (check-sat) (pop)
(define-fun scan-step () Bool
 (=> (and step (inside t k) (found t rep j))
     (found (+ t 1) scan-next j)))
(push) (assert (not scan-step)) (check-sat) (pop)
(define-fun exact-key () Bool
 (= (hit foreign j)
    (and (= foreign batch) (inside j k) (accepted j) (permitted k)
         (= (authority j) 0) (= (authority k) 0)
         (not (host-permission j)) (not (host-permission k))
         (not (uses-ref j)) (not (uses-ref k))
         (= (name j) (name k)) (= (args j) (args k)))))
(push) (assert (not exact-key)) (check-sat) (pop)
(define-fun pure-congruence () Bool
 (=> (hit batch j)
     (and (accepted k) (= (row-bytes k) (row-bytes j)) (= (whole k) (whole j))
          (= (data-bytes (whole k)) (data-bytes (whole j))))))
(push) (assert (not pure-congruence)) (check-sat) (pop)
(define-fun batch-local () Bool
 (and (=> (distinct foreign batch) (not (hit foreign j)))
      (=> (and prefix (not fresh))
          (and (inside rep k) (= (owner (slot rep)) batch) (not evaluated)))
      (=> (and start proceed)
          (and evaluated (= row-slot 0) (= (owner-next 0) batch)
               (= (origin-next 0) 0) (= (cache-next 0) (whole 0))))))
(push) (assert (not batch-local)) (check-sat) (pop)
(define-fun slot-bounds () Bool
 (=> ready
     (and (counts (+ k 1) unique-next) (inside row-slot unique-next)
          (= (inside row-slot u) (not fresh)) (= (= row-slot u) fresh)
          (<= (+ k 1) n) (<= unique-next n))))
(push) (assert (not slot-bounds)) (check-sat) (pop)
(define-fun no-unoccupied-slot () Bool
 (=> (and ready (occupied t) (inside t unique-next))
     (and (inside (origin-next t) (+ k 1)) (= (slot-next (origin-next t)) t))))
(push) (assert (not no-unoccupied-slot)) (check-sat) (pop)
(define-fun ordered-prefix-step () Bool
 (=> (and ready (inside j (+ k 1)))
     (and (accepted j) (inside (slot-next j) unique-next)
          (= (owner-next (slot-next j)) batch) (= (result j) (whole j))
          (=> (< j k) (and (= (slot-next j) (slot j)) (= (result j) (cache (slot j))))))))
(push) (assert (not ordered-prefix-step)) (check-sat) (pop)
(define-fun prefix-partition-step () Bool
 (=> (and ready (inside j k))
     (= (= (slot-next j) (slot-next k)) (same j k))))
(push) (assert (not prefix-partition-step)) (check-sat) (pop)
(define-fun unchanged-partition () Bool
 (=> (and ready (prefix-pair j t) (inside j k) (inside t k))
     (= (= (slot-next j) (slot-next t)) (same j t))))
(push) (assert (not unchanged-partition)) (check-sat) (pop)
(define-fun nonadjacent () Bool
 (=> (and ready (inside j k) (< (+ j 1) k) (same j k))
     (and (not fresh) (<= 0 rep j) (not evaluated) (= unique-next u)
          (= (slot-next j) row-slot) (= (result k) (whole j)))))
(push) (assert (not nonadjacent)) (check-sat) (pop)
(define-fun one-run-per-key () Bool
 (=> (and prefix proceed)
     (and (= evaluated fresh) (= unique-next (+ u (bit evaluated)))
          (=> (inside j k) (=> (same j k) (not evaluated))))))
(push) (assert (not one-run-per-key)) (check-sat) (pop)
(define-fun no-effects () Bool
 (and (= next-writes writes) (= next-refs refs)
      (=> (or (not (shape k)) (not (known (name k))) (not (= (authority k) 0))
              (host-permission k) (uses-ref k) (not (= (effects (name k) (args k)) 0))
              (retains (name k) (args k)))
          (and (not evaluated) inert))))
(push) (assert (not no-effects)) (check-sat) (pop)
(define-fun precheck () Bool
 (and (= (fits used extra size)
         (and (<= 0 used) (<= 0 extra) (<= 2 size) (<= (+ used extra size) limit)))
      (ite (fits used extra size)
           (and (<= 0 used (+ used extra) (checked-add used extra size) limit)
                (= (checked-add used extra size) (+ used extra size)))
           (= (checked-add used extra size) used))))
(push) (assert (not precheck)) (check-sat) (pop)
(define-fun header-delta () Bool
 (=> ready
     (and (<= 0 overhead 2)
          (= overhead (+ comma (bit (and fresh (or (= u 9) (= u 99)))))))))
(push) (assert (not header-delta)) (check-sat) (pop)
(define-fun serialization-step () Bool
 (=> (and ready proceed (serial k u input output prior-input prior-output))
     (serial (+ k 1) unique-next input-next output-next
             (+ prior-input (row-bytes k)) (+ prior-output (data-bytes (whole k))))))
(push) (assert (not serialization-step)) (check-sat) (pop)
(define-fun repeat-cost () Bool
 (=> (and ready (not fresh))
     (and (=> proceed (= output-next (+ output 1 (data-bytes (whole k)))))
          (=> (> (data-bytes (whole k)) (- (- limit output) 1)) inert))))
(push) (assert (not repeat-cost)) (check-sat) (pop)
(define-fun size-edges () Bool
 (and (fits 2 0 262142) (not (fits 2 0 262143))
      (fits 9 0 262135) (not (fits 9 0 262136))
      (fits 131076 1 131067) (not (fits 131077 1 131068))))
(push) (assert (not size-edges)) (check-sat) (pop)
(define-fun count-gate () Bool
 (and (valid-count 1) (valid-count 512)
      (=> (or (< n 1) (> n 512)) (and (not evaluated) inert (withheld n live u)))))
(push) (assert (not count-gate)) (check-sat) (pop)
(define-fun no-prefix-response () Bool
 (=> (and step (< (+ k 1) n)) (and (withheld k live u) hidden)))
(push) (assert (not no-prefix-response)) (check-sat) (pop)
(define-fun abort-sticky () Bool
 (and (=> (not live) (and inert (not evaluated) (withheld k live u)))
      (=> (or (not (accepted k)) (not input-ok) (not output-ok)) inert)))
(push) (assert (not abort-sticky)) (check-sat) (pop)
(define-fun atomic-final () Bool
 (=> (and step (= (+ k 1) n))
     (ite (and live (accepted k) input-ok output-ok)
          (and (= (code n proceed) 71) (= (visible n proceed) n)
               (= (reported n proceed unique-next) unique-next))
          (and inert (withheld k live u)))))
(push) (assert (not atomic-final)) (check-sat) (pop)
(define-fun last-repeat-bound () Bool
 (=> final-repeat
     (and (= proceed (<= cost 510))
          (=> proceed (= output-next (+ 9 (* 512 cost) 511)))
          (=> (> cost 510) inert))))
(push) (assert (not last-repeat-bound)) (check-sat) (pop)
(define-fun accepted-prefix () Bool
 (and (=> start (passes j))
      (=> (and (passes j) proceed (inside j (+ k 1))) (accepted j))))
(push) (assert (not accepted-prefix)) (check-sat) (pop)
(define-fun delivered-array () Bool
 (=> (and prefix (inside j (visible (+ k 1) proceed)))
     (and (= (code (+ k 1) proceed) 71) (= (+ k 1) n)
          (inside (slot-next j) (reported n proceed unique-next))
          (= (owner-next (slot-next j)) batch) (= (result j) (data52 (name j) (args j))))))
(push) (assert (not delivered-array)) (check-sat) (pop)

(define-fun mutant-ignore-name () Bool
 (and new-case (= (args 0) (args 1)) (distinct (name 0) (name 1))
      (distinct (cache 0) (result 1))))
(push) (assert mutant-ignore-name) (check-sat) (pop)
(define-fun mutant-ignore-argument-tail () Bool
 (and new-case (= (name 0) (name 1)) (= (head (args 0)) (head (args 1)))
      (= (tail (args 0)) 2) (= (tail (args 1)) 3) (distinct (cache 0) (result 1))))
(push) (assert mutant-ignore-argument-tail) (check-sat) (pop)
(define-fun mutant-ignore-authority () Bool
 (and (= n 2) (= k 1) (= j 0) (= u 1) live prefix (shape 1) input-ok
      (not (host-permission 1)) (not (uses-ref 1))
      (= (name 0) (name 1)) (= (args 0) (args 1)) (= (authority 1) 1)
      (not (hit batch 0)) inert))
(push) (assert mutant-ignore-authority) (check-sat) (pop)
(define-fun mutant-skip-host-check () Bool
 (and start (shape 0) (known (name 0)) (= (authority 0) 0) (host-permission 0)
      (not (uses-ref 0)) (= (effects (name 0) (args 0)) 0) (not (retains (name 0) (args 0)))
      input-ok (complete (name 0) (args 0)) (not evaluated) inert))
(push) (assert mutant-skip-host-check) (check-sat) (pop)
(define-fun mutant-eager-write () Bool
 (and start input-ok (shape 0) (known (name 0)) (plain 0) (= (effects (name 0) (args 0)) 1)
      (distinct (+ writes (effects (name 0) (args 0))) next-writes) inert))
(push) (assert mutant-eager-write) (check-sat) (pop)
(define-fun mutant-previous-batch () Bool
 (and start (= n 1) proceed (= batch 2) (= foreign 1) (= (owner 0) foreign)
      (= (cache 0) (whole 0)) (distinct (owner 0) (owner-next 0))
      (distinct u unique-next) evaluated))
(push) (assert mutant-previous-batch) (check-sat) (pop)
(define-fun mutant-only-check-neighbor () Bool
 (and (= n 3) (= k 2) (= u 2) (= j 0) (= rep 0) ready proceed
      (= (slot 0) 0) (= (slot 1) 1) (stored 1) (prefix-pair 0 1)
      (not (same 1 2)) (same 0 2) (distinct (+ u 1) unique-next)))
(push) (assert mutant-only-check-neighbor) (check-sat) (pop)
(define-fun mutant-merge-by-value () Bool
 (and new-case (= (whole 0) (whole 1)) (distinct (slot-next 0) (slot-next 1))
      (distinct u unique-next)))
(push) (assert mutant-merge-by-value) (check-sat) (pop)
(define-fun mutant-off-by-one-slot () Bool
 (and repeat-case proceed (= unique-next 1) (not (inside u unique-next))
      (distinct (cache u) (result 1))))
(push) (assert mutant-off-by-one-slot) (check-sat) (pop)
(define-fun mutant-swap-results () Bool
 (and new-case (distinct (result 0) (whole 1)) (distinct (result 1) (whole 0))))
(push) (assert mutant-swap-results) (check-sat) (pop)
(define-fun mutant-flatten-data () Bool
 (and repeat-case proceed (distinct (first-element (whole 0)) (result 1))))
(push) (assert mutant-flatten-data) (check-sat) (pop)
(define-fun mutant-skip-repeat-charge () Bool
 (and repeat-case (= (data-bytes (whole 0)) 131068) (<= output limit)
      (> (+ output 1 cost) limit) input-ok inert))
(push) (assert mutant-skip-repeat-charge) (check-sat) (pop)
(define-fun mutant-miss-header-growth () Bool
 (and (= k 9) (= n 10) (= u 9) (= j 0) ready fresh live input-ok
      (= output 262111) (= cost 32) (fits output comma cost) (not output-ok) inert))
(push) (assert mutant-miss-header-growth) (check-sat) (pop)
(define-fun mutant-wrap-before-check () Bool
 (and start input-ok (accepted 0) (= cost 4294967328)
      (fits output overhead (- cost 4294967296)) (not output-ok) inert))
(push) (assert mutant-wrap-before-check) (check-sat) (pop)
(define-fun mutant-ignore-row-brackets () Bool
 (and start (= n 1) (accepted 0) output-ok (= (row-bytes 0) 262143)
      (<= (row-bytes 0) limit) (not input-ok) inert))
(push) (assert mutant-ignore-row-brackets) (check-sat) (pop)
(define-fun mutant-ignore-count () Bool
 (and (= n 513) (= k 512) live (accepted k) input-ok output-ok
      (= (+ k 1) n) (not (expose n live)) inert))
(push) (assert mutant-ignore-count) (check-sat) (pop)
(define-fun mutant-publish-before-final () Bool
 (and (= n 512) (= k 511) (= u 1) (= j 0) prefix live (permitted k)
      (not (complete (name k) (args k))) input-ok output-ok
      (= (visible n live) 512) (= (visible n proceed) 0) inert))
(push) (assert mutant-publish-before-final) (check-sat) (pop)
(define-fun mutant-clear-failure () Bool
 (and (= n 3) (= k 2) (not live) (accepted k) input-ok output-ok
      (= (code n (accepted k)) 71) (= (code n proceed) (- 1)) inert))
(push) (assert mutant-clear-failure) (check-sat) (pop)
(define-fun mutant-retain-ref () Bool
 (and start input-ok (shape 0) (plain 0) (known (name 0)) (= (effects (name 0) (args 0)) 0)
      (retains (name 0) (args 0)) (distinct (+ refs 1) next-refs) inert))
(push) (assert mutant-retain-ref) (check-sat) (pop)
(define-fun mutant-omit-last-copy () Bool
 (and final-repeat (= cost 511) (= output 261640) (= (+ output 1 cost) 262152)
      (= (visible n live) 512) (not output-ok) inert))
(push) (assert mutant-omit-last-copy) (check-sat) (pop)
