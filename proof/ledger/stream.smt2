(include "proof/ledger/bundle.smt2")
(declare-sort Compact 0)
(declare-fun encode (Task Arguments) Compact)
(declare-fun task-of (Compact) Task)
(declare-fun args-of (Compact) Arguments)
(declare-fun compact-size (Compact) Int)
(declare-fun raw (Int) Compact)
(declare-fun bucket (Compact) Int)
(declare-fun byte-of (DataArray Int) Int)
(declare-fun pool (Int) Int)
(declare-fun offset (Int) Int)
(declare-fun span (Int) Int)
(declare-fun position (Int) Int)
(declare-const z Int)
(declare-const pick Int)
(declare-const fast Bool)
(declare-const closed Bool)
(define-fun key ((i Int)) Compact (encode (name i) (args i)))
(define-fun encoded ((i Int)) Int (compact-size (key i)))
(define-fun roundtrip ((i Int)) Bool
 (and (= (task-of (key i)) (name i)) (= (args-of (key i)) (args i))
      (= (encoded i) (row-bytes i))))
(define-fun byte-hit ((i Int)) Bool
 (and (inside i k) (accepted i) (permitted k) (= (key i) (key k))))
(define-fun pick-next () Int (ite (and (= pick (- 1)) (byte-hit t)) t pick))
(define-fun miss () Bool (= pick (- 1)))
(define-fun width ((x Int)) Int (+ 1 (bit (>= x 10)) (bit (>= x 100))))
(define-fun entries () Int (+ u (bit miss)))
(define-fun separators ((r Int)) Int (ite (> r 0) (- r 1) 0))
(define-fun body () Int (+ prior-output (separators k)))
(define-fun slice ((off Int) (len Int) (bound Int)) Bool
 (and (<= 0 off bound limit) (<= 2 len (- bound off))))
(define-fun ref-ok ((i Int)) Bool
 (=> (inside i k)
     (and (slice (offset i) (span i) used) (= (span i) (data-bytes (whole i)))
          (slice (position i) (span i) body)
          (=> (inside z (span i)) (= (pool (+ (offset i) z)) (byte-of (whole i) z))))))
(define-fun mapped ((i Int) (h Int)) Bool
 (=> (and (inside i k) (inside h k))
     (ite (same i h) (and (= (offset i) (offset h)) (= (span i) (span h)))
          (or (<= (+ (offset i) (span i)) (offset h))
              (<= (+ (offset h) (span h)) (offset i))))))
(define-fun totals ((rows Int) (distinct-rows Int) (in-size Int) (out-size Int)
                    (in-items Int) (out-items Int)) Bool
 (and (serial rows distinct-rows in-size out-size in-items out-items)
      (=> (= rows 0) (and (= in-items 0) (= out-items 0)))))
(define-fun aligned () Bool
 (and prefix (= pick rep) (roundtrip k)
      (totals k u input output prior-input prior-output) (<= 0 used prior-output)
      (ref-ok pick) (ref-ok j) (mapped pick j)))
(define-fun addr () Int (ite miss used (offset pick)))
(define-fun len () Int (ite miss (data-bytes (whole k)) (span pick)))
(define-fun dest () Int (+ prior-output k))
(define-fun start-of-data () Int (+ 6 (width entries)))
(define-fun in-base () Int (+ 2 prior-input k))
(define-fun out-base () Int (+ start-of-data dest 2))
(define-fun in-total () Int (+ in-base (encoded k)))
(define-fun out-total () Int (+ out-base len))
(define-fun within ((base Int) (delta Int)) Bool
 (and (<= 0 base limit) (<= 2 delta (- limit base))))
(define-fun alloc () Bool (ite miss (within used len) (and (inside pick k) (slice addr len used))))
(define-fun stage () Bool
 (and live step (accepted k) (within in-base (encoded k)) (within out-base len) alloc))
(define-fun filled () Int (ite (and stage miss) (+ used len) used))
(define-fun byte-next ((p Int)) Int
 (ite (and (<= used p) (< p filled)) (byte-of (whole k) (- p used)) (pool p)))
(define-fun addr-next ((i Int)) Int (ite (= i k) addr (offset i)))
(define-fun len-next ((i Int)) Int (ite (= i k) len (span i)))
(define-fun dest-next ((i Int)) Int (ite (= i k) dest (position i)))
(define-fun get-byte ((i Int) (r Int)) Int (byte-next (+ (addr-next i) r)))
(define-fun absolute ((i Int)) Int (+ start-of-data (dest-next i)))
(define-fun ref-step ((i Int)) Bool
 (and (slice (addr-next i) (len-next i) filled)
      (= (len-next i) (data-bytes (whole i))) (slice (dest-next i) (len-next i) (+ dest len))
      (=> (inside z (len-next i)) (= (get-byte i z) (byte-of (whole i) z)))))
(define-fun mapped-next ((i Int) (h Int)) Bool
 (ite (same i h) (and (= (addr-next i) (addr-next h)) (= (len-next i) (len-next h)))
      (or (<= (+ (addr-next i) (len-next i)) (addr-next h))
          (<= (+ (addr-next h) (len-next h)) (addr-next i)))))
(define-fun ordered ((i Int)) Bool
 (and (=> (and (> k 0) (= i 0)) (= (position i) 0))
      (=> (and (inside i k) (= (+ i 1) k)) (= (+ (position i) (span i)) body))
      (=> (and (inside i k) (inside (+ i 1) k))
          (= (+ (position i) (span i) 1) (position (+ i 1))))))
(define-fun final-row () Bool (= (+ k 1) n))
(define-fun fallback () Bool (or (not fast) (not stage) (and final-row (not closed))))
(define-fun publish () Bool (and final-row (not fallback)))
(define-fun emitted () Int (ite publish out-total 0))
(define-fun eager-success () Bool (and closed (expose (+ k 1) proceed)))
(define-fun eager-size () Int (ite eager-success output-next 0))
(define-fun observable-size () Int (ite fallback eager-size emitted))
(define-fun stream-code () Int (ite publish 71 (- 1)))
(define-fun observable-code () Int (ite fallback (code (+ k 1) (and closed proceed)) stream-code))
(define-fun first-row () Bool
 (and start (= used 0) (= prior-input 0) (= prior-output 0) (= pick (- 1)) (roundtrip 0)))
(define-fun advancing () Bool (and aligned stage))
(define-fun visible-byte () Bool
 (and advancing publish (inside j n) (inside z (len-next j))))
(define-fun two () Bool
 (and pair-case aligned (roundtrip 0) fast closed (= (offset 0) 0) (= (position 0) 0)
      (= used (span 0)) (= prior-input 12) (= prior-output used)))
(define-fun reused () Bool
 (and two repeat-case (= used 3) (= z 1) (= (pool 1) 49) publish))
(define-fun different () Bool
 (and two new-case (= used 3) (= len 3) (= z 1) (= (pool 1) 49)
      (= (byte-of (whole 1) 1) 50) publish))
(define-fun widened () Bool
 (and aligned live fast closed final-row (= u k) miss (accepted k) (= used prior-output)
      (= output 262111) (= len 32) input-ok alloc (within (+ 1 output) len)
      (= out-total 262145) fallback (= emitted 0)))
(declare-fun wire (Int) Int)
(define-fun copying () Bool (and publish (inside j n) (inside z (len-next j))))
(define-fun cursor () Int (+ (absolute j) z))
(define-fun wire-next ((p Int)) Int
 (ite (and copying (= p cursor)) (get-byte j z) (wire p)))
(define-fun copied ((progress Int) (i Int)) Bool
 (=> (inside i progress) (= (wire (+ (absolute j) i)) (byte-of (result j) i))))

(define-fun codec-parity () Bool
 (=> (and (roundtrip j) (roundtrip k))
     (and (= (= (key j) (key k)) (and (= (name j) (name k)) (= (args j) (args k))))
          (= (byte-hit j) (hit batch j)))))
(push) (assert (not codec-parity)) (check-sat) (pop)
(define-fun lookup-base () Bool
 (=> (and (= rep (- 1)) (= pick (- 1))) (and (= pick rep) (found 0 pick j))))
(push) (assert (not lookup-base)) (check-sat) (pop)
(define-fun lookup-step () Bool
 (=> (and step (inside t k) (roundtrip t) (roundtrip k) (= pick rep) (found t rep j))
     (and (= pick-next scan-next) (found (+ t 1) pick-next j))))
(push) (assert (not lookup-step)) (check-sat) (pop)
(define-fun stream-base () Bool
 (=> first-row
     (and aligned miss (ordered j) (mapped j t) (ref-ok j)
          (= in-base 2) (= out-base 9) (= addr 0) (= dest 0))))
(push) (assert (not stream-base)) (check-sat) (pop)
(define-fun same-payload () Bool
 (=> (and aligned (accepted k))
     (and (= entries unique-next) (= (result k) (whole k))
          (= len cost) (= (encoded k) (row-bytes k)))))
(push) (assert (not same-payload)) (check-sat) (pop)
(define-fun decimal-width () Bool
 (=> (and aligned (accepted k))
     (and (= (width entries) (digits unique-next))
          (= (- (width entries) (width u)) (bit (and miss (or (= u 9) (= u 99)))))
          (= in-base (+ input comma)) (= out-base (+ output overhead)))))
(push) (assert (not decimal-width)) (check-sat) (pop)
(define-fun same-admission () Bool
 (=> aligned (= stage proceed)))
(push) (assert (not same-admission)) (check-sat) (pop)
(define-fun pool-capacity () Bool
 (=> (and aligned proceed)
     (and alloc (<= 0 used filled limit) (<= filled (+ prior-output len))
          (< filled out-total) (slice addr len filled))))
(push) (assert (not pool-capacity)) (check-sat) (pop)
(define-fun ledger-step () Bool
 (=> advancing
     (and (= in-total input-next) (= out-total output-next)
          (totals (+ k 1) entries in-total out-total
                  (+ prior-input (encoded k)) (+ prior-output len)))))
(push) (assert (not ledger-step)) (check-sat) (pop)
(define-fun no-overwrite () Bool
 (=> (or (< z used) (>= z filled)) (= (byte-next z) (pool z))))
(push) (assert (not no-overwrite)) (check-sat) (pop)
(define-fun append-once () Bool
 (=> (and advancing miss)
     (and (= addr used) (= filled (+ used len))
          (=> (inside z len) (= (byte-next (+ used z)) (byte-of (whole k) z))))))
(push) (assert (not append-once)) (check-sat) (pop)
(define-fun reuse-slice () Bool
 (=> (and advancing (not miss))
     (and (inside pick k) (= addr (offset pick)) (= len (span pick))
          (= filled used) (= (byte-next z) (pool z)) (= out-total (+ output 1 len)))))
(push) (assert (not reuse-slice)) (check-sat) (pop)
(define-fun slice-step () Bool
 (=> (and advancing (inside j (+ k 1))) (ref-step j)))
(push) (assert (not slice-step)) (check-sat) (pop)
(define-fun slice-alias-step () Bool
 (=> (and advancing (inside j (+ k 1))) (mapped-next j k)))
(push) (assert (not slice-alias-step)) (check-sat) (pop)
(define-fun old-slices () Bool
 (=> (and advancing (inside j k) (inside t k) (mapped j t))
     (and (mapped-next j t) (= (addr-next j) (offset j))
          (= (dest-next j) (position j)) (= (len-next j) (span j)))))
(push) (assert (not old-slices)) (check-sat) (pop)
(define-fun nonadjacent-reuse () Bool
 (=> (and advancing (inside j k) (< (+ j 1) k) (roundtrip j) (= (key j) (key k)))
     (and (not miss) (= entries u) (= addr (offset j)) (= len (span j))
          (= filled used) (distinct dest (position j)))))
(push) (assert (not nonadjacent-reuse)) (check-sat) (pop)
(define-fun layout-step () Bool
 (=> (and advancing (ordered j) (inside j (+ k 1)))
     (and (=> (= j 0) (= (dest-next j) 0))
          (=> (< j k) (= (+ (dest-next j) (len-next j) 1) (dest-next (+ j 1))))
          (=> (= j k) (= (+ (absolute j) (len-next j) 2) out-total)))))
(push) (assert (not layout-step)) (check-sat) (pop)
(define-fun complete-before-output () Bool
 (=> (or (not final-row) (not closed) (not fast) (not stage))
     (and (not publish) (= emitted 0))))
(push) (assert (not complete-before-output)) (check-sat) (pop)
(define-fun reject-to-eager () Bool
 (=> (or (not (valid-count n)) (not live) (not (accepted k)) (not alloc)
          (not (within in-base (encoded k))) (not (within out-base len))
          (and final-row (not closed)) (not fast))
     (and fallback (= emitted 0) (= observable-size eager-size))))
(push) (assert (not reject-to-eager)) (check-sat) (pop)
(define-fun no-shortcut-output () Bool
 (=> (and aligned fast)
     (and (= publish eager-success) (= emitted eager-size)
          (=> (not proceed) fallback))))
(push) (assert (not no-shortcut-output)) (check-sat) (pop)
(define-fun wire-observation () Bool
 (=> aligned
     (and (= observable-size eager-size) (= observable-code (code (+ k 1) (and closed proceed)))
          (=> publish (and (= (reported n proceed unique-next) entries) (= (visible n proceed) n)
                           (= out-total (+ (header unique-next) prior-output k cost)))))))
(push) (assert (not wire-observation)) (check-sat) (pop)
(define-fun byte-observation () Bool
 (=> visible-byte
     (and (= (len-next j) (data-bytes (result j))) (= (get-byte j z) (byte-of (result j) z))
          (inside (+ (addr-next j) z) filled)
          (<= start-of-data (+ (absolute j) z)) (< (+ (absolute j) z) (- emitted 2)))))
(push) (assert (not byte-observation)) (check-sat) (pop)
(define-fun subtraction-bounds () Bool
 (and (= (slice used size extra) (and (<= 0 used) (<= 2 size) (<= (+ used size) extra limit)))
      (= (within used size) (and (<= 0 used) (<= 2 size) (<= (+ used size) limit)))))
(push) (assert (not subtraction-bounds)) (check-sat) (pop)
(define-fun endpoint-checks () Bool
 (and (slice 262142 2 262144) (not (slice 262143 2 262144)) (not (slice (- 1) 3 2))
      (within 2 262142) (not (within 2 262143)) (within 9 262135) (not (within 9 262136))
      (= (width 9) 1) (= (width 10) 2) (= (width 99) 2) (= (width 100) 3) (= (width 512) 3)))
(push) (assert (not endpoint-checks)) (check-sat) (pop)
(define-fun repeat-at-limit () Bool
 (=> (and aligned final-repeat fast closed)
     (and (= publish (<= len 510)) (= filled used)
          (=> publish (= emitted (+ 9 (* 512 len) 511))) (=> (> len 510) fallback))))
(push) (assert (not repeat-at-limit)) (check-sat) (pop)
(define-fun compact-key-bounds () Bool
 (=> advancing
     (and (slice prior-input (encoded k) (- limit (+ 2 k)))
          (=> (slice extra size prior-input)
              (and (<= (+ extra size) prior-input)
                   (slice extra size (+ prior-input (encoded k))))))))
(push) (assert (not compact-key-bounds)) (check-sat) (pop)
(define-fun bounded-overhead () Bool
 (=> aligned
     (and (<= 0 in-base (+ limit 1)) (<= 0 out-base (+ limit 2)))))
(push) (assert (not bounded-overhead)) (check-sat) (pop)
(define-fun copy-base () Bool
 (copied 0 t))
(push) (assert (not copy-base)) (check-sat) (pop)
(define-fun copy-step () Bool
 (=> (and visible-byte (copied z t) (inside t (+ z 1)))
     (= (wire-next (+ (absolute j) t)) (byte-of (result j) t))))
(push) (assert (not copy-step)) (check-sat) (pop)
(define-fun copy-containment () Bool
 (and (=> (or (not publish) (distinct extra cursor)) (= (wire-next extra) (wire extra)))
      (=> visible-byte (and (inside cursor emitted) (< cursor (- emitted 2))
                             (<= (+ (absolute j) (len-next j)) (- emitted 2))))))
(push) (assert (not copy-containment)) (check-sat) (pop)
(define-fun malformed-slice () Bool
 (=> (and (not miss) (or (not (inside pick k)) (< addr 0) (< len 2) (> (+ addr len) used)))
     (and fallback (not publish) (= (wire-next extra) (wire extra)))))
(push) (assert (not malformed-slice)) (check-sat) (pop)

(define-fun mutant-raw-key () Bool
 (and reused (distinct (raw 0) (raw 1)) (= (key 0) (key 1)) (distinct (+ u 1) entries)))
(push) (assert mutant-raw-key) (check-sat) (pop)
(define-fun mutant-bucket-key () Bool
 (and different (= (bucket (key 0)) (bucket (key 1))) (= (encoded 0) (encoded 1))
      (= (name 0) (name 1)) (distinct (args 0) (args 1)) (distinct (get-byte 0 z) (get-byte 1 z))))
(push) (assert mutant-bucket-key) (check-sat) (pop)
(define-fun mutant-lost-argument () Bool
 (and new-case (= (name 0) (name 1)) (distinct (args 0) (args 1))
      (roundtrip 0) (not (roundtrip 1)) (= (key 0) (key 1)) (byte-hit 0) (not (hit batch 0))))
(push) (assert mutant-lost-argument) (check-sat) (pop)
(define-fun mutant-compare-payload () Bool
 (and two new-case (= (whole 0) (whole 1)) (distinct (key 0) (key 1))
      (= entries 2) (distinct (addr-next 0) (addr-next 1))))
(push) (assert mutant-compare-payload) (check-sat) (pop)
(define-fun mutant-wrong-offset () Bool
 (and reused (= (pool 2) 93) (distinct (byte-next (+ addr z 1)) (byte-of (result 1) z))))
(push) (assert mutant-wrong-offset) (check-sat) (pop)
(define-fun mutant-inclusive-end () Bool
 (and reused (= (+ addr len) filled) (not (inside (+ addr len) filled))
      (not (slice addr (+ len 1) filled))))
(push) (assert mutant-inclusive-end) (check-sat) (pop)
(define-fun mutant-negative-offset () Bool
 (and repeat-case fast closed (= pick 0) (= used 2) (= addr (- 1)) (= len 3)
      (<= (+ addr len) used) (not alloc) fallback (= emitted 0)))
(push) (assert mutant-negative-offset) (check-sat) (pop)
(define-fun mutant-wrapped-end () Bool
 (and (= used 32) (= size 4294967295) (= extra 16) (<= size 4294967295)
      (<= (- (+ extra size) 4294967296) used) (not (slice extra size used))))
(push) (assert mutant-wrapped-end) (check-sat) (pop)
(define-fun mutant-overwrite-previous () Bool
 (and different (= (byte-of (whole 1) 0) 91) (= (pool 2) 93)
      (distinct (byte-of (whole 1) 0) (byte-next (- used 1)))))
(push) (assert mutant-overwrite-previous) (check-sat) (pop)
(define-fun mutant-copy-on-hit () Bool
 (and reused (= filled 3) (distinct (+ used len) filled)
      (distinct (addr-next 0) used) (= (addr-next 0) (addr-next 1))))
(push) (assert mutant-copy-on-hit) (check-sat) (pop)
(define-fun mutant-omit-duplicate () Bool
 (and reused (= entries 1) (= n 2) (= emitted 16)
      (distinct (+ (header entries) filled) emitted)))
(push) (assert mutant-omit-duplicate) (check-sat) (pop)
(define-fun mutant-reverse-rows () Bool
 (and different (= (absolute 0) 7) (= (absolute 1) 11)
      (distinct (get-byte 0 z) (byte-of (result 1) z))))
(push) (assert mutant-reverse-rows) (check-sat) (pop)
(define-fun mutant-forget-comma () Bool
 (and different (distinct (+ (absolute 0) (len-next 0)) (absolute 1))
      (distinct (+ (header entries) filled) emitted)))
(push) (assert mutant-forget-comma) (check-sat) (pop)
(define-fun mutant-publish-prefix () Bool
 (and first-row stage fast (= n 2) (not closed) (not fallback)
      (> out-total 0) (= emitted 0)))
(push) (assert mutant-publish-prefix) (check-sat) (pop)
(define-fun mutant-publish-after-refusal () Bool
 (and aligned fast closed live (= n 3) (= k 2) (= j 0) (= u 1) (= (span 0) 3)
      (permitted k) (not (complete (name k) (args k))) (> used 0)
      (= (code n live) 71) (= observable-code (- 1)) fallback (= emitted 0)))
(push) (assert mutant-publish-after-refusal) (check-sat) (pop)
(define-fun mutant-skip-trailer () Bool
 (and first-row fast (= n 1) stage (not closed) (= (code n proceed) 71)
      fallback (= emitted 0) (= observable-code (- 1))))
(push) (assert mutant-skip-trailer) (check-sat) (pop)
(define-fun mutant-lose-fallback () Bool
 (and first-row (not fast) (= n 1) closed proceed stage
      fallback (= stream-code (- 1)) (= observable-code 71) (> observable-size 0)))
(push) (assert mutant-lose-fallback) (check-sat) (pop)
(define-fun mutant-ten-entries () Bool
 (and widened (= k 9) (= entries 10)))
(push) (assert mutant-ten-entries) (check-sat) (pop)
(define-fun mutant-hundred-entries () Bool
 (and widened (= k 99) (= entries 100)))
(push) (assert mutant-hundred-entries) (check-sat) (pop)
(define-fun mutant-charge-pool-only () Bool
 (and aligned final-repeat fast closed (= len 511) (= used 511)
      (= out-total 262152) (< (+ start-of-data 2 used k) limit) fallback (= emitted 0)))
(push) (assert mutant-charge-pool-only) (check-sat) (pop)
(define-fun mutant-omit-input-brackets () Bool
 (and first-row (= n 1) fast closed (accepted 0) (= (encoded 0) 262143)
      (within 0 (encoded 0)) (= in-total 262145) output-ok fallback (= emitted 0)))
(push) (assert mutant-omit-input-brackets) (check-sat) (pop)
(define-fun mutant-phantom-prefix () Bool
 (and start (serial k u 2 10 0 1) (not (totals k u 2 10 0 1))))
(push) (assert mutant-phantom-prefix) (check-sat) (pop)
(define-fun mutant-shifted-write () Bool
 (and different (= j 0) (= (wire cursor) 63)
      (distinct (wire-next cursor) (wire cursor)) (distinct (wire cursor) (byte-of (result 0) z))))
(push) (assert mutant-shifted-write) (check-sat) (pop)
(define-fun mutant-unchecked-prefix () Bool
 (and first-row stage fast (= n 2) (= j 0) (= z 0)
      (= (byte-of (whole 0) z) 91) (= (wire cursor) 0)
      (distinct (get-byte j z) (wire-next cursor))))
(push) (assert mutant-unchecked-prefix) (check-sat) (pop)
