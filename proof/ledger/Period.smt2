(set-logic QF_UFLIA)
(declare-const n Int)
(declare-const p Int)
(declare-const offset Int)
(declare-const take Int)
(declare-const limit Int)
(declare-const tag Int)
(declare-const version Int)
(declare-const low Int)
(declare-const high Int)
(declare-const width Int)
(declare-const q Int)
(declare-const r Int)
(declare-const h Int)
(declare-const s Int)
(declare-const t Int)
(declare-const u Int)
(declare-const i Int)
(declare-const j Int)
(declare-const k Int)
(declare-const b Int)
(declare-const len Int)
(declare-const used Int)
(declare-const body Int)
(declare-const tail Int)
(declare-const input Int)
(declare-const output Int)
(declare-const scanned Int)
(declare-const measured Int)
(declare-const passed Bool)
(declare-fun row-length (Int) Int)
(declare-fun observation (Int Int) Int)
(declare-fun start (Int) Int)
(declare-fun wire (Int) Int)
(declare-fun row-ok (Int) Bool)
(define-fun in ((x Int) (size Int)) Bool (and (<= 0 x) (< x size)))
(define-fun byte ((x Int)) Bool (<= 0 x 255))
(define-fun u32 ((x Int)) Bool (<= 0 x 4294967295))
(define-fun u64 ((x Int)) Bool (<= 0 x 18446744073709551615))
(define-fun plan ((a Int) (b Int)) Bool (and (<= 1 a 65536) (<= 1 b 256) (<= b a)))
(define-fun valid () Bool (plan n p))
(define-fun selected () Bool (and valid (>= (- n p) 2)))
(define-fun mode () Int (ite selected 98 77))
(define-fun lo ((a Int)) Int (mod (- a 1) 256))
(define-fun hi ((a Int)) Int (div (- a 1) 256))
(define-fun count ((a Int) (b Int)) Int (+ 1 a (* 256 b)))
(define-fun header ((code Int) (v Int) (a Int) (b Int) (w Int)) Bool
 (and (= code 98) (= v 1) (byte a) (byte b) (byte w) (<= w (+ a (* 256 b)))))
(define-fun decoded () Bool (header tag version low high width))
(define-fun roundtrip () Bool
 (=> valid (and (header 98 1 (lo n) (hi n) (- p 1))
                (= (count (lo n) (hi n)) n) (= (+ 1 (- p 1)) p))))
(push) (assert (not roundtrip)) (check-sat) (pop)
(define-fun canonical () Bool
 (=> decoded (and (plan (count low high) (+ 1 width))
                  (= low (lo (count low high))) (= high (hi (count low high)))
                  (= width (- (+ 1 width) 1)))))
(push) (assert (not canonical)) (check-sat) (pop)
(define-fun strategy () Bool
 (=> valid (and (= (= mode 77) (<= 0 (- n p) 1))
                (= (= mode 98) (<= 2 (- n p) 65535)))))
(push) (assert (not strategy)) (check-sat) (pop)
(define-fun fits ((pos Int) (size Int) (cap Int)) Bool
 (and (u64 cap) (<= 0 pos cap) (<= 0 size (- cap pos))))
(define-fun window () Bool
 (and valid (fits offset take n) (> take 0) (<= 1 limit 8388608)))
(define-fun exact-range () Bool
 (= window (and valid (<= 0 offset) (> take 0) (<= (+ offset take) n)
                (<= 1 limit 8388608))))
(push) (assert (not exact-range)) (check-sat) (pop)
(define-fun cursors () Bool
 (=> (and window (in i take))
     (and (in (+ offset i) n) (u32 (+ offset take)) (u32 (+ offset i 1))
          (<= (+ offset i 1) (+ offset take) 65536))))
(push) (assert (not cursors)) (check-sat) (pop)
(define-fun nested () Bool
 (=> (and window (fits i j take) (> j 0) (in k j))
     (and (fits (+ offset i) j n) (in (+ i k) take)
          (= (+ (+ offset i) k) (+ offset (+ i k))))))
(push) (assert (not nested)) (check-sat) (pop)

(define-fun period () Bool (<= 1 p 256))
(define-fun cycles ((k Int)) Int
 (let ((b (- p 1)))
  (+ k
     (ite (= (mod b 2) 1) k 0)
     (ite (= (mod (div b 2) 2) 1) (* 2 k) 0)
     (ite (= (mod (div b 4) 2) 1) (* 4 k) 0)
     (ite (= (mod (div b 8) 2) 1) (* 8 k) 0)
     (ite (= (mod (div b 16) 2) 1) (* 16 k) 0)
     (ite (= (mod (div b 32) 2) 1) (* 32 k) 0)
     (ite (= (mod (div b 64) 2) 1) (* 64 k) 0)
     (ite (= (mod (div b 128) 2) 1) (* 128 k) 0))))
(define-fun cycle-step ((a Int)) Bool (= (cycles (+ a 1)) (+ (cycles a) p)))
(define-fun cycle-add ((a Int) (b Int)) Bool (= (cycles (+ a b)) (+ (cycles a) (cycles b))))
(define-fun cycle-order ((a Int) (b Int)) Bool (=> (< a b) (<= (+ (cycles a) p) (cycles b))))
(define-fun slot ((x Int)) Bool (in x p))
(define-fun split ((x Int) (d Int) (a Int)) Bool
 (and (>= d 0) (slot a) (= x (+ (cycles d) a))))
(define-fun carry ((a Int)) Int (ite (>= a p) 1 0))
(define-fun wrap ((a Int)) Int (ite (>= a p) (- a p) a))
(define-fun joined () Int (+ q r (carry (+ s t))))
(define-fun index () Int (wrap (+ s t)))
(define-fun unique-split ((a Int) (b Int) (x Int) (y Int)) Bool
 (=> (and (slot x) (slot y) (= (+ (cycles a) x) (+ (cycles b) y)))
     (and (= a b) (= x y))))
(push) (assert period)
(push) (assert (not (and (split 0 0 0) (= (cycles 1) p)))) (check-sat) (pop)
(push) (assert (not (cycle-step q))) (check-sat) (pop)
(push) (assert (not (cycle-add q r))) (check-sat) (pop)
(push) (assert (not (cycle-order q r))) (check-sat) (pop)
(push) (assert (cycle-order q r)) (assert (cycle-order r q))
(assert (not (unique-split q r s t))) (check-sat) (pop)
(pop)
(define-fun rotation () Bool
 (=> (split i q s)
     (and (split (+ i 1) (+ q (carry (+ s 1))) (wrap (+ s 1)))
          (split (+ i p) (+ q 1) s)
          (= (wrap (+ s 1)) (ite (= s (- p 1)) 0 (+ s 1))))))
(push) (assert period) (assert (cycle-step q)) (assert (not rotation)) (check-sat) (pop)
(define-fun composition () Bool
 (=> (and (split offset q s) (split i r t))
     (and (slot index) (split (+ offset i) joined index))))
(push) (assert period) (assert (cycle-add q r)) (assert (cycle-step (+ q r)))
(assert (not composition)) (check-sat) (pop)
(define-fun query () Bool
 (and window (in i take) (split offset q s) (split i r t) (split (+ offset i) h u)))
(define-fun aligned () Bool (=> query (and (= u index) (= h joined))))
(push) (assert period) (assert composition) (assert (unique-split joined h index u))
(assert (not aligned)) (check-sat) (pop)

(define-fun size ((x Int)) Bool (<= 3 x 16384))
(define-fun cell ((size Int) (pos Int) (x Int)) Bool
 (and (byte x) (in pos size)
      (ite (= pos (- size 1)) (= x 10) (>= x 32))
      (=> (= pos 0) (= x 123)) (=> (= pos (- size 2)) (= x 125))))
(define-fun delimiter () Bool
 (=> (and (size len) (cell len k b))
     (and (= (= b 10) (= k (- len 1))) (=> (< k (- len 1)) (<= 32 b 255))
          (=> (= k 0) (= b 123)) (=> (= k (- len 2)) (= b 125)))))
(push) (assert (not delimiter)) (check-sat) (pop)
(define-fun span ((rows Int) (bytes Int)) Bool
 (and (<= 0 rows 65536) (<= (* 3 rows) bytes (* 16384 rows))))
(define-fun prefix-step () Bool
 (=> (and (span i used) (< i 65536) (size len))
     (and (span (+ i 1) (+ used len)) (fits used len 1073741824) (u32 (+ used len)))))
(push) (assert (not (and (span 0 0) prefix-step))) (check-sat) (pop)
(define-fun packed () Int (+ 5 body))
(define-fun plain () Int (+ body tail))
(define-fun sizes () Bool (and valid (span p body) (span (- n p) tail)))
(define-fun wire-bound () Bool
 (=> sizes (and (span n plain) (<= 8 packed 4194309) (<= 3 plain 1073741824)
                (fits 5 body 4194309) (u32 packed) (u32 plain))))
(push) (assert (not wire-bound)) (check-sat) (pop)
(define-fun saving () Bool
 (=> (and sizes (= mode 98))
     (and (< packed plain) (>= (- plain packed) (- (* 3 (- n p)) 5)))))
(push) (assert (not saving)) (check-sat) (pop)
(define-fun response98 () Int
 (ite (and sizes selected passed (= scanned p)) packed 0))
(define-fun producer () Bool
 (and (=> (or (not valid) (< (- n p) 2) (not passed) (distinct scanned p)) (= response98 0))
      (=> (and sizes selected passed (= scanned p))
          (and (= response98 packed) (<= 8 response98 4194309) (< response98 plain)))))
(push) (assert (not producer)) (check-sat) (pop)
(define-fun minimum-rows () Bool
 (=> valid (and (span p (* 3 p)) (span (- n p) (* 3 (- n p)))
                (= (< (+ 5 (* 3 p)) (* 3 n)) selected))))
(push) (assert (not minimum-rows)) (check-sat) (pop)
(define-fun first-offset () Bool (and (= (start 0) 5) (span 0 (- (start 0) 5))))
(define-fun extent ((a Int)) Bool
 (and (size (row-length a)) (= (start (+ a 1)) (+ (start a) (row-length a)))))
(define-fun address ((a Int) (d Int)) Int (+ (start a) d))
(define-fun cursor-step () Bool
 (=> (and valid (slot s) (span s (- (start s) 5)) (extent s))
     (and (span (+ s 1) (- (start (+ s 1)) 5))
          (fits (start s) (row-length s) 4194309)
          (=> (in k (row-length s))
              (and (<= 5 (address s k)) (< (address s k) (start (+ s 1)))
                   (u32 (address s k)))))))
(push) (assert (not (and (=> (= (start 0) 5) first-offset) cursor-step))) (check-sat) (pop)
(define-fun at-byte ((a Int) (d Int)) Bool
 (and (extent a)
      (=> (in d (row-length a)) (cell (row-length a) d (wire (address a d))))))
(define-fun stored ((a Int) (d Int)) Bool
 (and (at-byte a d) (in d (row-length a)) (= (wire (address a d)) (observation a d))))
(define-fun slice-size ((a Int)) Int (- (start (+ a 1)) (start a)))
(define-fun exact-window () Bool
 (=> (and query (stored index k))
     (and (= (slice-size index) (row-length u)) (in k (row-length u))
          (= (wire (address index k)) (observation u k))
          (= (= k (- (row-length u) 1)) (= (wire (address index k)) 10)))))
(push) (assert aligned) (assert (not exact-window)) (check-sat) (pop)
(declare-fun measured-bytes (Int) Int)
(declare-fun reference-bytes (Int) Int)
(declare-fun emitted-byte (Int) Int)
(define-fun measure-step () Bool
 (= (measured-bytes (+ i 1)) (+ (measured-bytes i) (slice-size index))))
(define-fun reference-step () Bool
 (= (reference-bytes (+ i 1)) (+ (reference-bytes i) (row-length u))))
(define-fun equal-prefix ((a Int)) Bool (= (measured-bytes a) (reference-bytes a)))
(define-fun within-limit ((a Int)) Bool
 (and (span a (measured-bytes a)) (fits 0 (measured-bytes a) limit)))
(define-fun initial () Bool
 (=> (and window (= (measured-bytes 0) 0) (= (reference-bytes 0) 0))
     (and (equal-prefix 0) (within-limit 0))))
(push) (assert (not initial)) (check-sat) (pop)
(define-fun equal-prefix-step () Bool
 (=> (and query (extent index) measure-step reference-step (equal-prefix i))
     (equal-prefix (+ i 1))))
(push) (assert aligned) (assert (not equal-prefix-step)) (check-sat) (pop)
(define-fun checked-measure () Bool
 (=> (and query (extent index) measure-step (within-limit i))
     (= (fits (measured-bytes i) (slice-size index) limit) (within-limit (+ i 1)))))
(push) (assert (not checked-measure)) (check-sat) (pop)
(define-fun cap-step () Bool
 (=> (and window (in i take) (span i used) (size len))
     (and (= (fits used len limit) (<= (+ used len) limit))
          (=> (fits used len limit)
              (and (u32 (+ used len)) (<= (+ used len) 8388608)
                   (=> (in k len) (in (+ used k) limit))))
          (=> (and (not (fits used len limit)) (<= (+ used len) output)) (> output limit)))))
(push) (assert (not cap-step)) (check-sat) (pop)
(define-fun checked ((rows Int) (ok Bool)) Bool
 (=> (and ok (in j rows)) (at-byte j k)))
(define-fun scan-step () Bool
 (and (checked 0 true)
      (=> (and (slot i) (checked i passed))
          (checked (+ i 1) (and passed (at-byte i k))))))
(push) (assert (not scan-step)) (check-sat) (pop)
(define-fun prefix-row () Bool
 (=> (and valid (slot i) (split i q s)) (and (= s i) (= q 0))))
(push) (assert (unique-split q 0 s i)) (assert (not prefix-row)) (check-sat) (pop)
(define-fun fields () Bool
 (and (= tag (wire 0)) (= version (wire 1)) (= low (wire 2))
      (= high (wire 3)) (= width (wire 4))))
(define-fun encoded () Bool
 (and (= (wire 0) 98) (= (wire 1) 1) (= (wire 2) (lo n))
      (= (wire 3) (hi n)) (= (wire 4) (- p 1))))
(define-fun header-equivalence () Bool
 (=> fields (= (and valid encoded)
               (and decoded (= n (count low high)) (= p (+ 1 width))))))
(push) (assert (not header-equivalence)) (check-sat) (pop)
(define-fun complete () Bool
 (and fields decoded (= n (count low high)) (= p (+ 1 width))
      first-offset (= scanned p) passed (= (start p) input)
      (span p (- input 5)) (<= input 4194309)))
(define-fun ready () Bool
 (and complete window (= (measured-bytes 0) 0) (= measured take)
      (= output (measured-bytes measured)) (within-limit measured)))
(define-fun exposed () Int (ite ready output 0))
(define-fun byte-copy () Bool
 (= (emitted-byte (+ (measured-bytes i) k)) (wire (address index k))))
(define-fun reconstruction () Bool
 (=> (and ready query (stored index k) measure-step (equal-prefix i)
          (within-limit i) (<= (measured-bytes (+ i 1)) output) byte-copy)
     (let ((destination (+ (reference-bytes i) k)))
      (and (in destination exposed)
           (= (emitted-byte destination) (observation u k))
           (= (= (emitted-byte destination) 10) (= k (- (row-length u) 1)))))))
(push) (assert exact-window) (assert (not reconstruction)) (check-sat) (pop)
(define-fun final-size () Bool
 (=> (and ready (equal-prefix take)) (= exposed (reference-bytes take))))
(push) (assert (not final-size)) (check-sat) (pop)
(define-fun prefix-address () Bool
 (=> (and complete (slot j) (span j (- (start j) 5)) (extent j)
          (span (- p j 1) (- input (start (+ j 1)))) (in k (row-length j)))
     (and (<= 5 (address j k)) (in (address j k) input) (u32 (address j k)))))
(push) (assert (not prefix-address)) (check-sat) (pop)
(define-fun all-or-none () Bool
 (and (=> ready (and (= exposed output) (< 0 exposed) (<= exposed limit 8388608) (u32 exposed)))
      (=> (or (not decoded) (not window) (distinct scanned p) (not passed)
              (distinct (start p) input) (> input 4194309) (distinct measured take)
              (> output limit))
          (= exposed 0))))
(push) (assert (not all-or-none)) (check-sat) (pop)
(define-fun unqueried-fault () Bool
 (=> (and (checked scanned passed) (slot j) (not (at-byte j k))) (= exposed 0)))
(push) (assert (not unqueried-fault)) (check-sat) (pop)
(define-fun whole-window () Bool
 (=> (and ready (in i take) (span i used) (size len) (<= (+ used len) output) (in k len))
     (and (fits used len limit) (in (+ used k) exposed) (u32 (+ used k)))))
(push) (assert (not whole-window)) (check-sat) (pop)

(define-fun minimal () Bool
 (and (cell 3 0 123) (cell 3 1 125) (cell 3 2 10) (= body (* p 3)) (= tail (* 3 (- n p)))))
(define-fun mutant-single-repeat () Bool
 (and sizes minimal (= n 2) (= p 1) (= mode 77) (> packed plain)))
(push) (assert mutant-single-repeat) (check-sat) (pop)
(define-fun mutant-single-tie () Bool
 (and sizes (= n 2) (= p 1) (= body 5) (= tail 5) (= mode 77) (= packed plain)))
(push) (assert mutant-single-tie) (check-sat) (pop)
(define-fun mutant-demand-three-repeats () Bool
 (and sizes minimal (= n 3) (= p 1) selected (= (+ packed 1) plain)))
(push) (assert mutant-demand-three-repeats) (check-sat) (pop)
(define-fun mutant-ignore-header () Bool
 (and sizes (= n p) (< body packed) (= body plain)))
(push) (assert mutant-ignore-header) (check-sat) (pop)
(define-fun mutant-swapped-count () Bool
 (and selected (= n 257) (= p 255) (distinct (count (hi n) (lo n)) n)))
(push) (assert mutant-swapped-count) (check-sat) (pop)
(define-fun mutant-unbiased-count () Bool
 (and selected (= n 65536) (= p 256) (not (byte (div n 256))) (not (byte p))
      (= (count (lo n) (hi n)) n) (= (+ 1 (- p 1)) p)))
(push) (assert mutant-unbiased-count) (check-sat) (pop)
(define-fun mutant-unused-row () Bool
 (and (= n 1) (= p 2) (byte (- p 1)) (not (header 98 1 (lo n) (hi n) (- p 1)))))
(push) (assert mutant-unused-row) (check-sat) (pop)
(define-fun mutant-offset-zero () Bool
 (and query selected (= p 3) (= n 8) (= offset 4) (= take 4) (= i 0)
      (= k 1) (= (row-length u) 4) (= (row-length t) 4)
      (stored u k) (stored t k) (distinct (wire (address t k)) (observation u k))))
(push) (assert mutant-offset-zero) (check-sat) (pop)
(define-fun mutant-missing-wrap () Bool
 (and query selected (= p 3) (= n 8) (= offset 5) (= take 3) (= i 1)
      (= index 0) (not (slot (+ s t)))))
(push) (assert mutant-missing-wrap) (check-sat) (pop)
(define-fun mutant-reset-tail () Bool
 (and query selected (= n 65536) (= p 256) (= offset 65535) (= take 1)
      (= u 255) (distinct u 0)))
(push) (assert mutant-reset-tail) (check-sat) (pop)
(define-fun mutant-drop-lf () Bool
 (and query selected (= p 1) (= n 3) (= offset 1) (= take 2) (= i 1)
      (= k 2) (= (row-length u) 3) (stored index k)
      (= (observation u k) 10) (not (in k (- (slice-size index) 1)))))
(push) (assert mutant-drop-lf) (check-sat) (pop)
(define-fun mutant-wrap-addition () Bool
 (and selected (u64 offset) (u64 take) (= limit 3) (= take 1)
      (= (+ offset take) 18446744073709551616) (not window)))
(push) (assert mutant-wrap-addition) (check-sat) (pop)
(define-fun mutant-overrun () Bool
 (and selected (= offset (- n 1)) (= take 2) (= limit 6) (in offset n) (not window)))
(push) (assert mutant-overrun) (check-sat) (pop)
(define-fun mutant-empty-take () Bool
 (and selected (= offset 0) (= take 0) (= limit 3) (fits offset take n) (not window)))
(push) (assert mutant-empty-take) (check-sat) (pop)
(define-fun mutant-large-limit () Bool
 (and selected (= offset 0) (= take 1) (= limit 8388609) (fits offset take n) (not window)))
(push) (assert mutant-large-limit) (check-sat) (pop)
(define-fun two-rows () Bool
 (and (= n 4) (= p 2) fields encoded (= offset 0) (= take 1) (= limit 3)
      (= (start 0) 5) (= (start 1) 8) (= (start 2) 11)
      (= (row-length 0) 3) (= (row-length 1) 3)
      (= (wire 5) 123) (= (wire 6) 125) (= (wire 7) 10)
      (= (wire 8) 123) (= (wire 10) 10) (= measured 1) (= output 3)))
(define-fun mutant-skip-unqueried () Bool
 (and two-rows (= input 11) (= (wire 9) 0) (= j 1) (= k 1)
      (= scanned 1) passed (checked scanned passed) (not (checked p passed))
      (not (in j take)) (= exposed 0)))
(push) (assert mutant-skip-unqueried) (check-sat) (pop)
(define-fun clean-scan () Bool (and two-rows (= (wire 9) 125) (= scanned p) passed))
(define-fun mutant-trailing () Bool
 (and clean-scan (= input 12) (< (start p) input) (= exposed 0)))
(push) (assert mutant-trailing) (check-sat) (pop)
(define-fun mutant-short () Bool
 (and clean-scan (= input 10) (> (start p) input) (= exposed 0)))
(push) (assert mutant-short) (check-sat) (pop)
(define-fun mutant-interior-lf () Bool
 (and (= len 4) (cell len 0 123) (cell len 2 125) (cell len 3 10) (not (cell len 1 10))))
(push) (assert mutant-interior-lf) (check-sat) (pop)
(define-fun mutant-long-line () Bool
 (and (= len 16385) (fits 5 len 4194309) (not (size len))))
(push) (assert mutant-long-line) (check-sat) (pop)
(define-fun one-slot () Bool
 (and valid fields encoded (= p 1) (= scanned p) passed (= (start 0) 5)
      (= (row-length 0) len) (extent 0) (= input (+ 5 len))
      (= offset 0) (= take n) (= measured take) (= limit 8388608)))
(define-fun mutant-truncate () Bool
 (and one-slot (= len 16384) (= n 513) (= output (* 16384 n))
      (= (* 512 len) limit) (> output limit) (= exposed 0)))
(push) (assert mutant-truncate) (check-sat) (pop)
(define-fun mutant-strict-limit () Bool
 (and one-slot (= len 16384) (= n 512) (= output (* 16384 n))
      (= exposed limit) ready))
(push) (assert mutant-strict-limit) (check-sat) (pop)
(define-fun mutant-infer-authenticity () Bool
 (and clean-scan (= input 11) ready (= j 0) (= k 1) (checked scanned passed)
      (distinct (wire (address j k)) (observation j k))))
(push) (assert mutant-infer-authenticity) (check-sat) (pop)
(define-fun mutant-shifted-destination () Bool
 (and clean-scan (= input 11) ready query (stored index k) (= k 2)
      (= (reference-bytes 0) 0) (within-limit i) measure-step reference-step byte-copy
      (= (emitted-byte k) 10) (not (in (+ k 1) exposed))))
(push) (assert mutant-shifted-destination) (check-sat) (pop)
(define-fun mutant-wrong-version () Bool
 (and valid (not (header 98 2 (lo n) (hi n) (- p 1)))
      (not (header 77 1 (lo n) (hi n) (- p 1)))))
(push) (assert mutant-wrong-version) (check-sat) (pop)
(define-fun mutant-zero-cap () Bool
 (and selected (= offset 0) (= take 1) (= limit 0) (not window)))
(push) (assert mutant-zero-cap) (check-sat) (pop)
