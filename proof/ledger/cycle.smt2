(set-logic QF_UFNIA)
(declare-const n Int)
(declare-const p Int)
(declare-const bytes Int)
(declare-const magic Int)
(declare-const version Int)
(declare-const low Int)
(declare-const high Int)
(declare-const width Int)
(declare-const flag Int)
(declare-const x Int)
(declare-const i Int)
(declare-const j Int)
(declare-const k Int)
(declare-const pinned Int)
(declare-const epoch Int)
(declare-const current Int)
(declare-const loads Int)
(declare-const writes Int)
(declare-const initial Int)
(declare-const passed Bool)
(declare-fun actor (Int) Int)
(declare-fun cursor (Int) Int)
(declare-fun permit (Int Int) Bool)
(declare-fun balance (Int Int Int) Int)
(define-fun byte ((b Int)) Bool (<= 0 b 255))
(define-fun word ((w Int)) Bool (<= 0 w 65535))
(define-fun lo ((w Int)) Int (mod w 256))
(define-fun hi ((w Int)) Int (div w 256))
(define-fun le ((a Int) (b Int)) Int (+ a (* 256 b)))
(define-fun digit ((d Int)) Int (ite (< d 10) (+ 48 d) (+ 87 d)))
(define-fun lower ((ch Int)) Bool (or (<= 48 ch 57) (<= 97 ch 102)))
(define-fun nibble ((ch Int)) Int (ite (<= ch 57) (- ch 48) (- ch 87)))
(define-fun dims ((count Int) (period Int)) Bool (and (<= 1 count 65536) (<= 1 period 256) (<= period count)))
(define-fun valid () Bool (dims n p))
(define-fun at ((slot Int)) Int (+ 5 (* 5 slot)))
(define-fun size ((period Int)) Int (+ 5 (* 5 period)))
(define-fun fits ((start Int) (amount Int) (limit Int)) Bool
 (and (<= 0 start) (<= 0 amount) (<= (+ start amount) limit)))
(define-fun layout ((tag Int) (v Int) (a Int) (b Int) (m Int) (len Int)) Bool
 (and (fits 0 5 len) (= tag 77) (= v 1) (byte a) (byte b) (byte m)
      (<= m (le a b)) (= len (size (+ 1 m)))))
(define-fun frame ((len Int)) Bool (layout 77 1 (lo (- n 1)) (hi (- n 1)) (- p 1) len))
(define-fun count () Int (+ 1 (le low high)))
(define-fun period () Int (+ 1 width))
(define-fun optional ((c Int)) Bool (<= (- 1) c 65535))
(define-fun present ((c Int)) Int (ite (= c (- 1)) 0 1))
(define-fun payload ((c Int)) Int (ite (= c (- 1)) 0 c))
(define-fun decode ((f Int) (c Int)) Int (ite (= f 0) (- 1) c))
(define-fun canonical ((f Int) (c Int)) Bool
 (and (word c) (or (and (= f 0) (= c 0)) (= f 1))))
(define-fun source ((s Int)) Bool (and (word (actor s)) (optional (cursor s))))
(define-fun entry-byte ((s Int) (field Int)) Int
 (let ((a (actor s)) (c (cursor s)))
  (ite (= field 0) (lo a)
   (ite (= field 1) (hi a)
    (ite (= field 2) (present c)
     (ite (= field 3) (lo (payload c)) (hi (payload c))))))))
(define-fun wire ((off Int)) Int
 (let ((pos (- off 5))) (entry-byte (div pos 5) (mod pos 5))))
(define-fun read-word ((off Int)) Int (le (wire off) (wire (+ off 1))))
(define-fun who ((s Int)) Int (le (lo (actor s)) (hi (actor s))))
(define-fun tag ((s Int)) Int (present (cursor s)))
(define-fun page ((s Int)) Int (le (lo (payload (cursor s))) (hi (payload (cursor s)))))
(define-fun from ((s Int)) Int (decode (tag s) (page s)))
(define-fun row ((idx Int)) Bool (and (<= 0 idx) (< idx n)))
(define-fun slot ((s Int)) Bool (and (<= 0 s) (< s p)))
(define-fun rotate ((s Int)) Int (ite (= (+ s 1) p) 0 (+ s 1)))
(define-fun rest () Int (mod n p))
(define-fun prefix () Int (- n rest))
(define-fun expected () Int (mod i p))
(define-fun checked ((s Int)) Bool
 (and (word (who s)) (canonical (tag s) (page s)) (permit pinned (who s))))
(define-fun covers ((extent Int) (gate Bool) (s Int)) Bool
 (=> (and gate (<= 0 s) (< s extent)) (checked s)))
(define-fun emit ((idx Int) (gate Bool)) Bool (and (frame bytes) (row idx) gate))
(define-fun command ((c Int)) Int (ite (= c (- 1)) 0 1))
(define-fun read-only ((op Int)) Bool (or (= op 0) (= op 1)))
(define-fun actions ((op Int)) Int (ite (read-only op) 0 1))
(define-fun following ((e Int) (op Int)) Int (ite (read-only op) e current))
(define-fun invariant ((idx Int) (s Int) (e Int) (opens Int) (changes Int)) Bool
 (and (<= 0 idx n) (= s (mod idx p)) (= e pinned) (= opens 1) (= changes initial)))
(define-fun reference () Int (balance pinned (actor expected) (cursor expected)))
(define-fun exact ((e Int) (a Int) (c Int) (lf Int)) Bool
 (and (= e pinned) (= a (actor expected)) (= c (cursor expected))
      (permit pinned a) (= (balance e a c) reference) (= lf 10)))
(define-fun running () Bool
 (and valid (invariant i j epoch loads writes) (emit i passed)
      (covers p passed j) (source j)))

(define-fun word-bijection () Bool
 (and
  (=> (word x) (and (byte (lo x)) (byte (hi x)) (= (le (lo x) (hi x)) x)))
  (=> (and (byte low) (byte high))
      (and (word (le low high)) (= (lo (le low high)) low) (= (hi (le low high)) high)))))
(push) (assert (not word-bijection)) (check-sat) (pop)
(define-fun lowercase-hex () Bool
 (=> (byte x)
  (let ((a (digit (div x 16))) (b (digit (mod x 16))))
   (and (lower a) (lower b) (= x (+ (* 16 (nibble a)) (nibble b)))))))
(push) (assert (not lowercase-hex)) (check-sat) (pop)
(define-fun header-roundtrip () Bool
 (=> valid
  (and (frame (size p)) (= (+ 1 (le (lo (- n 1)) (hi (- n 1)))) n)
       (= (+ 1 (- p 1)) p) (<= 10 (size p) 1285) (<= 20 (* 2 (size p)) 2570))))
(push) (assert (not header-roundtrip)) (check-sat) (pop)
(define-fun strict-length () Bool
 (= (layout magic version low high width bytes)
    (and (= magic 77) (= version 1) (byte low) (byte high) (byte width)
         (dims count period) (= bytes (+ 5 (* 5 period))))))
(push) (assert (not strict-length)) (check-sat) (pop)
(define-fun entry-extents () Bool
 (=> (and valid (frame bytes) (<= 0 j))
  (and (= (at p) bytes) (= (fits (at j) 5 bytes) (slot j))
       (=> (slot j) (and (<= 5 (at j)) (< (+ (at j) 4) bytes)
                         (= (+ (at j) 5) (at (+ j 1))))))))
(push) (assert (not entry-extents)) (check-sat) (pop)
(define-fun cursor-canonical () Bool
 (and
  (=> (optional x)
      (and (canonical (present x) (payload x)) (= (decode (present x) (payload x)) x)))
  (=> (canonical flag x)
      (and (optional (decode flag x)) (= flag (present (decode flag x)))
           (= x (payload (decode flag x)))))
  (distinct (decode 0 0) (decode 1 0))))
(push) (assert (not cursor-canonical)) (check-sat) (pop)
(define-fun decoded () Bool
 (and (= (who j) (read-word (at j))) (= (tag j) (wire (+ (at j) 2)))
      (= (page j) (read-word (+ (at j) 3)))))
(define-fun entry-roundtrip () Bool
 (=> (and valid (slot j) (source j))
  (and (= (who j) (actor j)) (= (from j) (cursor j))
       (canonical (tag j) (page j))
       (=> (<= 0 k 4) (byte (wire (+ (at j) k)))))))
(push) (assert (not (and decoded entry-roundtrip))) (check-sat) (pop)
(define-fun span ((b Int)) Bool
 (or (= p (+ b 1)) (= p (+ b 2)) (= p (+ b 3)) (= p (+ b 4)) (= p (+ b 5)) (= p (+ b 6)) (= p (+ b 7)) (= p (+ b 8))
     (= p (+ b 9)) (= p (+ b 10)) (= p (+ b 11)) (= p (+ b 12)) (= p (+ b 13)) (= p (+ b 14)) (= p (+ b 15)) (= p (+ b 16))))
(define-fun partition () Bool
 (or (<= p 0) (> p 256) (span 0) (span 16) (span 32) (span 48) (span 64) (span 80) (span 96) (span 112)
     (span 128) (span 144) (span 160) (span 176) (span 192) (span 208) (span 224) (span 240)))
(define-fun no-unused-pattern () Bool
 (=> valid
  (and (=> (row i) (slot expected))
       (=> (slot j) (and (row j) (= (mod j p) j))))))
(push) (assert (not (and partition no-unused-pattern))) (check-sat) (pop)
(define-fun rotation-step () Bool
 (=> (and valid (row i))
  (and (= (mod 0 p) 0) (= (rotate expected) (mod (+ i 1) p))
       (= (mod (+ i p) p) expected))))
(push) (assert partition) (assert (not rotation-step)) (check-sat-using (then simplify split-clause solve-eqs smt)) (pop)
(define-fun partial-cycle () Bool
 (=> valid
  (and (<= 1 (div n p) n) (= prefix (* (div n p) p)) (<= 0 rest) (< rest p)
       (= (mod (- n 1) p) (ite (= rest 0) (- p 1) (- rest 1)))
       (=> (and (row i) (>= i prefix)) (and (= expected (- i prefix)) (< expected rest))))))
(push) (assert partition) (assert (not partial-cycle)) (check-sat-using (then simplify split-clause solve-eqs smt)) (pop)
(define-fun host-scan () Bool
 (=> (and valid (slot j) (slot k))
  (and (covers 0 true j)
       (=> (covers k passed j) (covers (+ k 1) (and passed (checked k)) j)))))
(push) (assert (not host-scan)) (check-sat) (pop)
(define-fun host-denial () Bool
 (=> (and valid (slot j) (covers p passed j)
           (or (not (permit pinned (who j))) (not (canonical (tag j) (page j)))))
      (not (emit i passed))))
(push) (assert (not host-denial)) (check-sat) (pop)
(define-fun read-epoch () Bool
 (=> valid
  (and (invariant 0 0 pinned 1 initial)
       (=> (and (invariant i j epoch loads writes) (emit i passed))
        (let ((op (command (from j))))
         (invariant (+ i 1) (rotate j) (following epoch op)
                    (+ loads (actions op)) (+ writes (actions op))))))))
(push) (assert rotation-step) (assert (not read-epoch)) (check-sat) (pop)
(define-fun ordered-response () Bool
 (=> running (exact epoch (who j) (from j) 10)))
(push) (assert (not ordered-response)) (check-sat) (pop)
(define-fun no-overrun () Bool
 (=> valid
  (and (not (emit n passed)) (not (emit i false))
       (=> (emit i passed)
           (and (<= 1 (+ i 1) n) (= bytes (at p)) (fits (at expected) 5 bytes)
                (= (+ writes (actions (command (from expected)))) writes))))))
(push) (assert (not no-overrun)) (check-sat) (pop)

(define-fun mutant-trailing-data () Bool
 (and valid (= bytes (+ 1 (size p)))
      (<= (size p) bytes) (not (frame bytes))))
(push) (assert mutant-trailing-data) (check-sat) (pop)
(define-fun mutant-short-entry () Bool
 (and valid (= bytes (- (size p) 1)) (<= 5 bytes)
      (not (fits (at (- p 1)) 5 bytes)) (not (frame bytes))))
(push) (assert mutant-short-entry) (check-sat) (pop)
(define-fun mutant-unused-entry () Bool
 (and (= n 1) (= p 2) (byte (- p 1)) (not (frame (size p)))))
(push) (assert mutant-unused-entry) (check-sat) (pop)
(define-fun mutant-swapped-bytes () Bool
 (and (word x) (distinct (le (hi x) (lo x)) x)))
(push) (assert mutant-swapped-bytes) (check-sat) (pop)
(define-fun mutant-invalid-none () Bool
 (and (= flag 0) (word x) (> x 0) (not (canonical flag x))))
(push) (assert mutant-invalid-none) (check-sat) (pop)
(define-fun mutant-bad-flag () Bool
 (and (byte flag) (> flag 1) (word x) (not (canonical flag x))))
(push) (assert mutant-bad-flag) (check-sat) (pop)
(define-fun mutant-rotated-tail () Bool
 (and running (= n 8) (= p 3) (= i 7) (source 0) (checked 0) (= (from 0) (from j))
      (not (exact epoch (who 0) (from 0) 10))
      (distinct reference (balance epoch (who 0) (from 0)))))
(push) (assert mutant-rotated-tail) (check-sat) (pop)
(define-fun mutant-aliased-actor () Bool
 (and running (= n 1) (= p 1) (word (+ 64 (who j)))
      (not (permit pinned (+ 64 (who j))))
      (not (exact epoch (+ 64 (who j)) (from j) 10))))
(push) (assert mutant-aliased-actor) (check-sat) (pop)
(define-fun mutant-lost-zero-cursor () Bool
 (and running (= n 1) (= p 1) (= (cursor j) 0)
      (not (exact epoch (who j) (- 1) 10))
      (distinct reference (balance epoch (who j) (- 1)))))
(push) (assert mutant-lost-zero-cursor) (check-sat) (pop)
(define-fun mutant-altered-cursor () Bool
 (and running (= n 65535) (= p 256) (= i 65534) (= j 254) (= (cursor j) 65535)
      (not (exact epoch (who j) 0 10)) (distinct reference (balance epoch (who j) 0))))
(push) (assert mutant-altered-cursor) (check-sat) (pop)
(define-fun mutant-changed-epoch () Bool
 (and running (= n 65536) (= p 256) (= i 65535) (= j 255) (= (actor j) 65535) (distinct pinned current)
      (not (exact current (who j) (from j) 10))
      (distinct reference (balance current (who j) (from j)))))
(push) (assert mutant-changed-epoch) (check-sat) (pop)
(define-fun mutant-skipped-permission () Bool
 (and (= n 3) (= p 2) (= i 1) (source 0) (source 1)
      (checked 0) (not (permit pinned (who 1))) (covers 1 true 1)
      (emit i true) (not (covers p true 1))))
(push) (assert mutant-skipped-permission) (check-sat) (pop)
(define-fun mutant-implicit-write () Bool
 (and running (= n 1) (= p 1)
      (not (invariant (+ i 1) (rotate j) epoch loads (+ writes (actions 2))))))
(push) (assert mutant-implicit-write) (check-sat) (pop)
(define-fun mutant-extra-row () Bool
 (and valid (= bytes (size p)) (= i n) (<= i n)
      (not (emit i true)) (slot expected)))
(push) (assert mutant-extra-row) (check-sat) (pop)
(define-fun mutant-lost-newline () Bool
 (and running (= n 1) (= p 1) (not (exact epoch (who j) (from j) 0))))
(push) (assert mutant-lost-newline) (check-sat) (pop)
