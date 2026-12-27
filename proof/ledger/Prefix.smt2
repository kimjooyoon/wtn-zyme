(set-logic QF_UFLIA)
(declare-const n Int)
(declare-const p Int)
(declare-const offset Int)
(declare-const budget Int)
(declare-const stop Int)
(declare-const other Int)
(declare-const more Int)
(declare-const i Int)
(declare-const j Int)
(declare-const k Int)
(declare-const input Int)
(declare-const consumed Int)
(declare-const checked Int)
(declare-const header98-ok Bool)
(declare-const all-rows-ok Bool)
(declare-fun length-with-lf (Int) Int)
(declare-fun boundary (Int) Int)
(declare-fun source-byte (Int) Int)
(define-fun header () Int 16)
(define-fun ceiling () Int 8388608)
(define-fun dimensions () Bool (and (<= 1 p 256) (<= (+ p 2) n 65536)))
(define-fun validated () Bool
 (and header98-ok dimensions all-rows-ok (= checked p) (= consumed input)
      (<= (+ 5 (* 3 p)) input (+ 5 (* 16384 p)))))
(define-fun request ((a Int) (b Int)) Bool
 (and validated (<= 0 a) (< a n) (<= header b ceiling)))
(define-fun width ((size Int)) Bool (<= 3 size 16384))
(define-fun delta ((a Int) (b Int)) Int (- (boundary b) (boundary a)))
(define-fun row ((a Int)) Bool
 (and (<= 0 a) (< a n) (width (length-with-lf a))
      (= (delta a (+ a 1)) (length-with-lf a))))
(define-fun range-bound ((a Int) (b Int)) Bool
 (and (<= 0 a b n) (<= (* 3 (- b a)) (delta a b) (* 16384 (- b a)))))
(define-fun suffix ((a Int)) Int (- n a))
(define-fun cost ((a Int) (b Int)) Int (+ header (delta a b)))
(define-fun fits ((a Int) (b Int) (cap Int)) Bool
 (and (<= a b n) (<= (delta a b) (- cap header))))
(define-fun prefix ((a Int) (b Int) (cap Int)) Bool
 (and (request a cap) (range-bound a b) (fits a b cap)))
(define-fun lookahead ((b Int)) Bool (or (= b n) (row b)))
(define-fun needed ((b Int)) Int (ite (= b n) 0 (length-with-lf b)))
(define-fun appendable ((a Int) (b Int) (cap Int)) Bool
 (and (< b n) (<= (needed b) (- cap header (delta a b)))))
(define-fun stopped ((a Int) (b Int) (cap Int)) Bool
 (and (prefix a b cap) (lookahead b) (not (appendable a b cap))))
(define-fun success () Bool (stopped offset stop budget))
(define-fun take () Int (- stop offset))
(define-fun payload () Int (delta offset stop))
(define-fun next () Int (+ offset take))
(define-fun next-row-bytes () Int (needed next))
(define-fun reply-size () Int (ite success (+ header payload) 0))
(define-fun uint16 ((v Int)) Bool (<= 0 v 65535))
(define-fun uint32 ((v Int)) Bool (<= 0 v 4294967295))
(define-fun range-base () Bool
 (=> (<= 0 i n) (and (range-bound i i) (= (delta i i) 0))))
(push) (assert (not range-base)) (check-sat) (pop)
(define-fun range-step () Bool
 (=> (and (range-bound i j) (row j)) (range-bound i (+ j 1))))
(push) (assert (not range-step)) (check-sat) (pop)
(define-fun increasing () Bool
 (=> (and (range-bound i j) (< i j))
     (and (< (boundary i) (boundary j)) (< (cost offset i) (cost offset j)))))
(push) (assert (not increasing)) (check-sat) (pop)
(define-fun absolute-bounds () Bool
 (=> (and dimensions (= (boundary 0) 0) (range-bound 0 i) (range-bound i j) (range-bound 0 j))
     (and (<= 0 (boundary i) (boundary j) 1073741824)
          (uint32 (delta i j)) (<= header (cost i j) 1073741840) (uint32 (cost i j)))))
(push) (assert (not absolute-bounds)) (check-sat) (pop)
(define-fun initial-prefix () Bool
 (=> (request offset budget) (prefix offset offset budget)))
(push) (assert (not initial-prefix)) (check-sat) (pop)
(define-fun state () Bool (and (prefix offset stop budget) (lookahead stop)))
(define-fun room () Int (- budget header payload))
(define-fun arithmetic () Bool
 (=> state (and (<= 0 room (- ceiling header)) (uint32 (+ next 1))
                (<= 0 (+ payload next-row-bytes) (- (+ ceiling 16384) header))
                (uint32 (+ header payload next-row-bytes))
                (=> (< stop n) (<= (+ take 1) (suffix offset) 65536)))))
(push) (assert (not arithmetic)) (check-sat) (pop)
(define-fun exact-step () Bool
 (=> state (= (appendable offset stop budget) (fits offset (+ stop 1) budget))))
(push) (assert (not exact-step)) (check-sat) (pop)
(define-fun progress-step () Bool
 (=> (and state (appendable offset stop budget))
     (and (prefix offset (+ stop 1) budget)
          (= (delta offset (+ stop 1)) (+ payload next-row-bytes))
          (<= 0 (suffix (+ stop 1))) (< (suffix (+ stop 1)) (suffix stop))
          (< (cost offset stop) (cost offset (+ stop 1))))))
(push) (assert (not progress-step)) (check-sat) (pop)
(define-fun exhausted () Bool
 (=> (and state (= stop n)) (and success (= next-row-bytes 0) (not (fits offset (+ stop 1) budget)))))
(push) (assert (not exhausted)) (check-sat) (pop)
(define-fun stop-condition () Bool
 (=> state (= success (or (= next n) (< room next-row-bytes)))))
(push) (assert (not stop-condition)) (check-sat) (pop)
(define-fun shorter-fits () Bool
 (=> (and success (<= offset i stop) (range-bound i stop)) (fits offset i budget)))
(push) (assert (not shorter-fits)) (check-sat) (pop)
(define-fun beyond ((a Int) (b Int) (cap Int) (c Int)) Bool
 (=> (and (stopped a b cap) (< b c) (range-bound (+ b 1) c))
     (and (> (cost a c) cap) (not (fits a c cap)))))
(push) (assert (not (beyond offset stop budget i))) (check-sat) (pop)
(define-fun exact-cut () Bool
 (=> (and success (<= offset i n)
          (ite (<= i stop) (range-bound i stop) (range-bound (+ stop 1) i)))
     (= (fits offset i budget) (<= i stop))))
(push) (assert shorter-fits) (assert (beyond offset stop budget i))
(assert (not exact-cut)) (check-sat) (pop)
(define-fun gap ((b Int) (c Int)) Bool
 (=> (< b c) (range-bound (+ b 1) c)))
(define-fun monotone-budget ((a Int) (b Int) (small Int) (c Int) (large Int)) Bool
 (=> (and (stopped a b small) (stopped a c large) (<= small large) (gap c b)) (<= b c)))
(push) (assert (beyond offset other more stop))
(assert (not (monotone-budget offset stop budget other more))) (check-sat) (pop)
(define-fun unique-prefix () Bool
 (=> (and success (stopped offset other budget) (gap stop other) (gap other stop)) (= stop other)))
(push) (assert (monotone-budget offset stop budget other budget))
(assert (monotone-budget offset other budget stop budget))
(assert (not unique-prefix)) (check-sat) (pop)
(define-fun descriptor-only () Bool
 (and (= take 0) (= payload 0) (= next offset)
      (= next-row-bytes (length-with-lf offset)) (= reply-size header)))
(define-fun no-fit () Bool
 (=> (and success (row offset) (gap offset stop))
     (and (= descriptor-only (> (+ header (length-with-lf offset)) budget))
          (= (= take 0) descriptor-only) (= (= payload 0) descriptor-only))))
(push) (assert (not no-fit)) (check-sat) (pop)
(define-fun next-exact () Bool
 (=> success (and (<= offset next n) (= (= next n) (= next-row-bytes 0))
                  (=> (< next n) (and (width next-row-bytes) (< room next-row-bytes)
                                      (= next-row-bytes (delta next (+ next 1))))))))
(push) (assert (not next-exact)) (check-sat) (pop)
(define-fun continuation () Bool
 (=> (and success (< next n))
     (and (request next (+ header next-row-bytes))
          (<= (+ header next-row-bytes) 16400)
          (= (fits next (+ next 1) more) (>= more (+ header next-row-bytes))))))
(push) (assert (not continuation)) (check-sat) (pop)
(define-fun progress () Bool
 (=> (and success (< next n) (stopped next other more) (gap next other))
     (and (= (> other next) (>= more (+ header next-row-bytes)))
          (=> (>= more 16400) (< (suffix other) (suffix next))))))
(push) (assert (not progress)) (check-sat) (pop)
(define-fun minimum-increase () Bool
 (=> (and success (< next n) (stopped offset other more) (<= budget more)
          (gap stop other) (gap other stop) (=> (<= other stop) (range-bound (+ other 1) (+ stop 1))))
     (= (< stop other) (>= more (+ reply-size next-row-bytes)))))
(push) (assert (not minimum-increase)) (check-sat) (pop)
(define-fun budget-includes-header () Bool
 (=> success (and (= reply-size (cost offset next)) (<= 16 reply-size budget ceiling)
                  (<= 0 payload 8388592) (<= (* 3 take) payload (* 16384 take)))))
(push) (assert (not budget-includes-header)) (check-sat) (pop)
(define-fun count-bounds () Bool
 (=> success
     (and (<= 0 take (suffix offset)) (<= take (div (- budget header) 3))
          (or (= next n) (>= take (div (- budget header) 16384)))
          (=> (and (= budget ceiling) (>= (suffix offset) 511)) (>= take 511)))))
(push) (assert (not count-bounds)) (check-sat) (pop)
(define-fun descriptor-threshold () Bool
 (=> (and success descriptor-only)
     (and (< budget (+ header next-row-bytes))
          (<= 19 (+ header next-row-bytes) 16400)
          (not (appendable next next (- (+ header next-row-bytes) 1)))
          (appendable next next (+ header next-row-bytes)))))
(push) (assert (not descriptor-threshold)) (check-sat) (pop)
(define-fun reject () Bool
 (=> (or (not header98-ok) (not all-rows-ok) (distinct checked p) (distinct consumed input)
         (not dimensions) (> input 4194309) (< offset 0) (>= offset n)
         (< budget 16) (> budget ceiling) (not (lookahead stop))
         (appendable offset stop budget)) (= reply-size 0)))
(push) (assert (not reject)) (check-sat) (pop)


(define-fun midpoint () Int (+ i (div (+ (- j i) 1) 2)))
(define-fun narrow () Bool
 (=> (and success (<= offset i stop j n) (< i j)
          (ite (<= midpoint stop) (range-bound midpoint stop) (gap stop midpoint)))
     (let ((keep (fits offset midpoint budget)))
      (let ((lo (ite keep midpoint i)) (hi (ite keep j (- midpoint 1))))
       (and (<= i lo stop hi j) (< (- hi lo) (- j i)) (uint32 (+ i j 1)))))))
(push) (assert (not narrow)) (check-sat) (pop)
(define-fun descriptor-bounds () Bool
 (=> success (and (uint32 take) (uint32 payload) (uint32 next) (uint16 next-row-bytes)
                  (<= take 65536) (<= next 65536) (<= next-row-bytes 16384))))
(push) (assert (not descriptor-bounds)) (check-sat) (pop)
(define-fun octet ((v Int) (pos Int)) Int
 (mod (ite (= pos 0) v
       (ite (= pos 1) (div v 256)
        (ite (= pos 2) (div v 65536) (div v 16777216)))) 256))
(define-fun descriptor ((pos Int)) Int
 (ite (= pos 0) 100
  (ite (= pos 1) 1
   (ite (< pos 6) (octet take (- pos 2))
    (ite (< pos 10) (octet payload (- pos 6))
     (ite (< pos 14) (octet next (- pos 10)) (octet next-row-bytes (- pos 14))))))))
(define-fun read16 ((a Int)) Int (+ (descriptor a) (* 256 (descriptor (+ a 1)))))
(define-fun read32 ((a Int)) Int (+ (read16 a) (* 65536 (read16 (+ a 2)))))
(define-fun layout () Bool
 (=> success (and (= (descriptor 0) 100) (= (descriptor 1) 1)
                  (=> (<= 0 k 15) (<= 0 (descriptor k) 255))
                  (= (read32 2) take) (= (read32 6) payload)
                  (= (read32 10) next) (= (read16 14) next-row-bytes))))
(push) (assert descriptor-bounds) (assert (not layout)) (check-sat) (pop)
(define-fun contains ((a Int) (b Int) (v Int)) Bool (and (<= a v) (< v b)))
(define-fun origin ((a Int) (pos Int)) Int (+ (boundary a) (- pos header)))
(define-fun data ((a Int) (pos Int)) Int (source-byte (origin a pos)))
(define-fun row-intact () Bool
 (=> (and success (contains offset next i) (row i) (range-bound offset i)
          (range-bound (+ i 1) next) (contains 0 (length-with-lf i) k)
          (= (source-byte (- (boundary (+ i 1)) 1)) 10))
     (let ((pos (+ (cost offset i) k)))
      (and (contains header reply-size pos)
           (= (origin offset pos) (+ (boundary i) k))
           (= (data offset pos) (source-byte (+ (boundary i) k)))
           (=> (= k (- (length-with-lf i) 1)) (= (data offset pos) 10))))))
(push) (assert (not row-intact)) (check-sat) (pop)
(define-fun consecutive () Bool (and success (< next n) (stopped next other more)))
(define-fun partition () Bool
 (=> consecutive
     (and (= (contains offset other i) (or (contains offset next i) (contains next other i)))
          (not (and (contains offset next i) (contains next other i)))
          (= (+ take (- other next)) (- other offset))
          (= (+ payload (delta next other)) (delta offset other))
          (= (+ reply-size (cost next other)) (+ 32 (delta offset other)))
          (=> (= other n) (= (+ take (- other next)) (suffix offset))))))
(push) (assert (not partition)) (check-sat) (pop)
(define-fun reassembly () Bool
 (=> (and consecutive (contains 0 (delta offset other) k))
     (let ((first (< k payload)))
      (let ((a (ite first offset next)) (pos (+ header (ite first k (- k payload)))))
       (and (contains header (ite first reply-size (cost next other)) pos)
            (= (origin a pos) (+ (boundary offset) k))
            (= (data a pos) (source-byte (+ (boundary offset) k))))))))
(push) (assert (not reassembly)) (check-sat) (pop)
(define-fun seam () Bool
 (=> (and consecutive (> take 0) (> other next))
     (and (= (+ (origin offset (- reply-size 1)) 1) (origin next header))
          (= (delta next (+ next 1)) next-row-bytes))))
(push) (assert (not seam)) (check-sat) (pop)
(define-fun progress-chain () Bool
 (=> (and consecutive (>= more (+ header next-row-bytes)))
     (and (<= 0 (suffix other)) (< (suffix other) (suffix next))
          (= (+ (suffix other) (- other next)) (suffix next)))))
(push) (assert (not progress-chain)) (check-sat) (pop)


(define-fun two-lengths () Bool
 (and (= n 4) (= p 2) (= consumed 13)
      (= (length-with-lf 0) 5) (= (length-with-lf 1) 3)
      (= (length-with-lf 2) 5) (= (length-with-lf 3) 3)
      (= (boundary 0) 0) (= (boundary 1) 5) (= (boundary 2) 8)
      (= (boundary 3) 13) (= (boundary 4) 16)))
(define-fun page ((a Int) (cap Int) (b Int)) Bool
 (and two-lengths success (= offset a) (= budget cap) (= stop b)))
(define-fun mutant-header-free () Bool
 (and (page 0 16 0) (<= (delta offset n) budget) (> (cost offset n) budget)))
(push) (assert mutant-header-free) (check-sat) (pop)
(define-fun mutant-empty-reply () Bool
 (and (page 0 16 0) (= payload 0) (= reply-size 16) (= next 0) (= (read16 14) 5)))
(push) (assert mutant-empty-reply) (check-sat) (pop)
(define-fun mutant-skip-large-first () Bool
 (and (page 0 19 0) (fits 1 2 budget) (not (fits 0 1 budget))))
(push) (assert mutant-skip-large-first) (check-sat) (pop)
(define-fun mutant-strip-lf () Bool
 (and (page 0 20 0) (= (+ header (- next-row-bytes 1)) budget) (= (source-byte 4) 10)))
(push) (assert mutant-strip-lf) (check-sat) (pop)
(define-fun mutant-strict-fit () Bool
 (and (page 0 21 1) (= reply-size budget) (= take 1) (= next-row-bytes 3)))
(push) (assert mutant-strict-fit) (check-sat) (pop)
(define-fun mutant-truncate-last () Bool
 (and (page 0 23 1) (> room 0) (= (+ budget 1) (cost offset (+ stop 1)))))
(push) (assert mutant-truncate-last) (check-sat) (pop)
(define-fun mutant-report-deficit () Bool
 (and (page 0 23 1) (distinct next-row-bytes (- (cost offset (+ stop 1)) budget))))
(push) (assert mutant-report-deficit) (check-sat) (pop)
(define-fun mutant-short-prefix () Bool
 (and (page 0 24 2) (prefix offset 1 budget) (not (stopped offset 1 budget))))
(push) (assert mutant-short-prefix) (check-sat) (pop)
(define-fun mutant-relative-next () Bool
 (and (page 2 21 3) (distinct (read32 10) take)))
(push) (assert mutant-relative-next) (check-sat) (pop)
(define-fun mutant-need-current () Bool
 (and (page 1 19 2) (distinct (length-with-lf offset) (read16 14))))
(push) (assert mutant-need-current) (check-sat) (pop)
(define-fun mutant-read-past-end () Bool
 (and (page 3 19 4) (= (read16 14) 0) (distinct next-row-bytes (length-with-lf 0))))
(push) (assert mutant-read-past-end) (check-sat) (pop)
(define-fun mutant-assume-progress () Bool
 (and (page 0 20 0) (= more 20) (stopped next next more)
      (stopped next 1 (+ header next-row-bytes))))
(push) (assert mutant-assume-progress) (check-sat) (pop)
(define-fun mutant-bigger-always-advances () Bool
 (and (page 0 21 1) (= more 23) (> more budget) (stopped offset stop more)))
(push) (assert mutant-bigger-always-advances) (check-sat) (pop)
(define-fun mutant-swap-count-bytes () Bool
 (and (page 0 24 2) (distinct take (+ (* 256 (descriptor 2)) (descriptor 3)))))
(push) (assert mutant-swap-count-bytes) (check-sat) (pop)
(define-fun repeated ((size Int)) Bool
 (and (= p 1) (= n 65536) (= input (+ 5 size)) (= (boundary 0) 0)
      (= (length-with-lf 0) size) (= (boundary 1) size)
      (= (boundary n) (* 65536 size)) (= offset 0) success))
(define-fun mutant-u16-count () Bool
 (and (repeated 3) (= stop n) (= budget 196624)
      (= (read16 2) 0) (= (read16 10) 0) (= (read32 2) 65536) (= (read32 10) 65536)))
(push) (assert mutant-u16-count) (check-sat) (pop)
(define-fun mutant-u8-needed () Bool
 (and (repeated 16384) (= stop 0) (= budget 16399)
      (= (descriptor 14) 0) (= (read16 14) 16384) (stopped next 1 16400)
      (= (length-with-lf 1) 16384) (= (boundary 2) 32768)))
(push) (assert mutant-u8-needed) (check-sat) (pop)
(define-fun mutant-uncapped-block () Bool
 (and (repeated 16384) (= budget ceiling) (= stop 511)
      (= (boundary 511) (* 511 16384)) (= (boundary 512) (* 512 16384))
      (= (length-with-lf 511) 16384) (= (delta offset 512) budget) (not (fits offset 512 budget))))
(push) (assert mutant-uncapped-block) (check-sat) (pop)
(define-fun mutant-exclusive-ceiling () Bool
 (and success (= p 32) (= n 512) (= input (+ 5 524287)) (= offset 0) (= stop n)
      (= (boundary 0) 0) (= (boundary 32) (- (* 32 16384) 1))
      (= (boundary n) (* 16 (boundary 32))) (= reply-size budget ceiling)))
(push) (assert mutant-exclusive-ceiling) (check-sat) (pop)
(define-fun paired () Bool
 (and (page 0 24 2) consecutive (= other 4) (= more 24)))
(define-fun mutant-repeat-seam () Bool
 (and paired (= (source-byte 7) 10) (= (source-byte 8) 123)
      (distinct (data offset (- reply-size 1)) (data next header))))
(push) (assert mutant-repeat-seam) (check-sat) (pop)
(define-fun mutant-skip-seam () Bool
 (and paired (stopped (+ next 1) other more)
      (< (+ payload (delta (+ next 1) other)) (delta offset other))))
(push) (assert mutant-skip-seam) (check-sat) (pop)
(define-fun mutant-join-descriptors () Bool
 (and paired (> (+ reply-size (cost next other)) (cost offset other))))
(push) (assert mutant-join-descriptors) (check-sat) (pop)
(define-fun unchecked-frame () Bool
 (and two-lengths header98-ok (= offset 0) (= stop 1) (= budget 21)
      (= (cost offset stop) budget) (= reply-size 0)))
(define-fun mutant-trailing () Bool
 (and unchecked-frame all-rows-ok (= checked p) (= input (+ consumed 1))))
(push) (assert mutant-trailing) (check-sat) (pop)
(define-fun mutant-ignore-unseen-row () Bool
 (and unchecked-frame (= consumed input) (= checked p) (not all-rows-ok)))
(push) (assert mutant-ignore-unseen-row) (check-sat) (pop)
(define-fun mutant-early-commit () Bool
 (and unchecked-frame (= consumed input) (= checked 1) all-rows-ok))
(push) (assert mutant-early-commit) (check-sat) (pop)
(define-fun mutant-underflow () Bool
 (and two-lengths validated (= offset 0) (= budget 15) (= stop 1) (= reply-size 0)
      (< payload (+ 18446744073709551616 (- budget header)))))
(push) (assert mutant-underflow) (check-sat) (pop)
(define-fun mutant-no-cap () Bool
 (and two-lengths validated (= offset 0) (= budget 8388609) (= stop n)
      (fits offset stop budget) (= reply-size 0)))
(push) (assert mutant-no-cap) (check-sat) (pop)
(define-fun mutant-terminal-request () Bool
 (and two-lengths validated (= offset n) (= budget header) (= stop n)
      (fits offset stop budget) (= reply-size 0)))
(push) (assert mutant-terminal-request) (check-sat) (pop)
(define-fun mutant-accept-near-period () Bool
 (and header98-ok all-rows-ok (= checked p) (= consumed input 13)
      (= n 3) (= p 2) (= budget 21) (= offset 0) (= stop 1)
      (= (boundary 0) 0) (= (boundary 1) 5) (fits offset stop budget) (= reply-size 0)))
(push) (assert mutant-accept-near-period) (check-sat) (pop)
(define-fun mutant-ignore-tag () Bool
 (and two-lengths (not header98-ok) all-rows-ok (= checked p) (= consumed input)
      (= budget 32) (= offset 0) (= stop n) (fits offset stop budget) (= reply-size 0)))
(push) (assert mutant-ignore-tag) (check-sat) (pop)
