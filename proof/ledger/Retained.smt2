(set-logic QF_UFLIA)
(declare-const n Int) (declare-const p Int) (declare-const writes Int)
(declare-const pin Int) (declare-const frame Int) (declare-const bytes Int)
(declare-const batch Int) (declare-const questions Int) (declare-const sizes Int)
(declare-const program-valid Bool) (declare-const canonical Bool)
(declare-const mode Int) (declare-const host-program Bool) (declare-const words Int)
(declare-const signed-family Int) (declare-const signed-version Int) (declare-const signed-mode Int)
(declare-const signed-pin Int) (declare-const signed-bytes Int) (declare-const signed-frame Int)
(declare-const signed-batch Int) (declare-const signed-questions Int)
(declare-fun binding (Int Int Int Int Int Int Int Int) Int)
(declare-fun compiled (Int Int Int Int Int) Int)
(declare-fun preview (Int Int Int Int) Int)
(declare-const grant Int)
(define-fun legal () Bool
 (and program-valid (<= 1 bytes 65536) (<= 1 writes 65536) (<= 1 p n 65536)))
(define-fun selects () Bool (and (<= 1 p 256) (<= (+ p 2) n 65536)))
(define-fun route ((op Int)) Int
 (ite (or (= op 101) (= op 102)) (ite selects 101 78)
      (ite (or (= op 80) (= op 81)) 80 78)))
(define-fun tag ((op Int)) Int
 (binding 64 1 (route op) pin bytes frame batch questions))
(define-fun plan ((op Int)) Int (compiled (route op) pin (tag op) sizes frame))
(define-fun view ((op Int)) Int (preview (route op) (tag op) sizes grant))
(define-fun routing () Bool
 (=> legal (and (= (= (route 101) 101) (and (<= p 256) (>= (- n p) 2)))
                (= (route 101) (route 102)) (= (tag 102) (tag 101))
                (= (route 78) 78) (= (route 79) 78) (= (route 80) 80) (= (route 81) 80))))
(push) (assert (not routing)) (check-sat) (pop)
(define-fun fallback () Bool
 (=> (and legal (or (> p 256) (< (- n p) 2)))
     (and (= (plan 101) (plan 78)) (= (tag 101) (tag 78)) (= (view 102) (view 79)))))
(push) (assert (not fallback)) (check-sat) (pop)
(define-fun bound ((m Int) (v Int) (f Int) (b Int) (reads Int)) Bool
 (and (= signed-family 64) (= signed-version 1) (= signed-mode m)
      (= signed-pin v) (= signed-bytes bytes) (= signed-frame f)
      (= signed-batch b) (= signed-questions reads)))
(define-fun transcript-match () Bool (bound mode pin frame batch questions))
(define-fun opened () Bool
 (and host-program (= mode 101) (= words 10) legal canonical selects transcript-match))
(define-fun domain-bound () Bool
 (=> opened
     (and (= (route 101) mode) (distinct signed-mode 78) (distinct signed-mode 80)
          (= (tag 101) (binding signed-family signed-version signed-mode signed-pin
                                signed-bytes signed-frame signed-batch signed-questions)))))
(push) (assert (not domain-bound)) (check-sat) (pop)

(declare-const mask Int) (declare-const need Int)
(declare-const alo Int) (declare-const ahi Int) (declare-const clo Int) (declare-const chi Int)
(declare-const rlo Int) (declare-const rhi Int)
(declare-const cash Int) (declare-const step Int) (declare-const count Int)
(declare-const first-actor Int) (declare-const last-actor Int)
(declare-const first-claim Int) (declare-const last-claim Int)
(declare-const first-recipient Int) (declare-const last-recipient Int)
(declare-const debit Int) (declare-const peak Int)
(declare-const op Int) (declare-const who Int) (declare-const arg Int) (declare-const amount Int)
(define-fun interval ((lo Int) (hi Int)) Bool (<= 0 lo hi 65535))
(define-fun bit ((m Int) (a Int)) Bool
 (= 1 (mod (ite (= a 0) m
        (ite (= a 2) (div m 4) (ite (= a 3) (div m 8) (ite (= a 4) (div m 16)
        (ite (= a 5) (div m 32) (ite (= a 6) (div m 64) (div m 128))))))) 2)))
(define-fun permits ((a Int)) Bool (=> (bit need a) (bit mask a)))
(define-fun host-scope () Bool
 (and (<= 0 mask 511) (interval alo ahi) (interval clo chi) (interval rlo rhi)
      (<= 0 cash 18446744073709551615) (<= 0 step 18446744073709551615)
      (<= 1 count 18446744073709551615)))
(define-fun covers () Bool
 (and host-scope (<= 5 need 255) (bit need 0) (bit mask 0)
      (permits 2) (permits 3) (permits 4) (permits 5) (permits 6) (permits 7)
      (<= alo first-actor last-actor ahi)
      (=> (or (bit need 5) (bit need 6)) (<= clo first-claim last-claim chi))
      (=> (bit need 7) (<= rlo first-recipient last-recipient rhi))
      (<= 0 debit cash) (<= 0 peak step) (<= writes count)))
(define-fun expanded-write () Bool
 (and (<= 2 op 7) (bit need op) (<= first-actor who last-actor) (<= 0 amount peak)
      (=> (<= 5 op 6) (<= first-claim arg last-claim))
      (=> (= op 7) (<= first-recipient arg last-recipient))))
(define-fun write-authorized () Bool
 (=> (and covers expanded-write)
     (and (bit mask op) (<= alo who ahi) (<= amount step)
          (=> (<= 5 op 6) (<= clo arg chi)) (=> (= op 7) (<= rlo arg rhi)))))
(push) (assert (not write-authorized)) (check-sat) (pop)
(declare-const i Int) (declare-const slot Int)
(declare-fun actor (Int Int) Int) (declare-fun cursor (Int Int) Int)
(define-fun expanded-read () Bool
 (and (<= 0 i) (< i n) (<= 0 slot) (< slot p)
      (<= first-actor (actor questions slot) last-actor)))
(define-fun read-authorized () Bool
 (=> (and covers expanded-read) (and (bit mask 0) (<= alo (actor questions slot) ahi))))
(push) (assert (not read-authorized)) (check-sat) (pop)

(declare-const inspected Int) (declare-const head Int)
(declare-const same-file Bool) (declare-const checked-batch Bool)
(declare-const atom-ok Bool) (declare-const known Bool)
(declare-const result-rev Int) (declare-const peer-rev Int)
(declare-const peer-ready Bool) (declare-const peer-writes Int)
(declare-const first Bool)
(declare-fun height (Int) Int)
(declare-fun document (Int) Int)
(declare-fun apply-batch (Int Int) Int)
(define-fun capacity ((k Int)) Bool
 (and (<= 0 (height pin) 65536) (<= 1 k (- 65536 (height pin)))))
(declare-const submit Bool)
(assert (= submit
 (and opened covers (= inspected pin) (capacity writes) same-file checked-batch)))
(define-fun candidate () Bool (and submit atom-ok))
(define-fun peer () Bool (and peer-ready (capacity peer-writes)))
(define-fun compare ((current Int) (allowed Bool)) Bool (and allowed (= current pin)))
(define-fun first-wins () Bool (compare head (ite first candidate peer)))
(define-fun middle () Int (ite first-wins (ite first result-rev peer-rev) head))
(define-fun second-wins () Bool (compare middle (ite first peer candidate)))
(define-fun final-head () Int (ite second-wins (ite first peer-rev result-rev) middle))
(define-fun won () Bool (ite first first-wins second-wins))
(define-fun peer-won () Bool (ite first second-wins first-wins))
(define-fun observed () Int (ite first head middle))
(define-fun committed-state () Int (apply-batch (document pin) batch))
(define-fun committed-count () Int (ite won writes 0))
(define-fun store-law () Bool
 (and (=> won (and (= (height result-rev) (+ (height pin) writes))
                    (= (document result-rev) committed-state)))
      (=> peer-won (= (height peer-rev) (+ (height pin) peer-writes)))))
(define-fun authorized () Bool
 (=> submit (and host-program (= mode 101) (= words 10) canonical transcript-match
                 (= signed-mode 101) selects (> mask 3) (bit mask 0) (= inspected pin)
                 (<= debit cash) (<= peak step) (<= writes count) same-file checked-batch)))
(push) (assert (not authorized)) (check-sat) (pop)
(define-fun strict-cap () Bool
 (=> submit (and (<= 1 (+ (height pin) writes) 65536) (<= 1 bytes 65536)
                 (<= 1 writes 65536) (<= 1 p 256) (<= (+ p 2) n 65536))))
(push) (assert (not strict-cap)) (check-sat) (pop)
(define-fun commit-guard () Bool
 (= won (and submit (= observed pin) atom-ok)))
(push) (assert (not commit-guard)) (check-sat) (pop)
(define-fun no-partial () Bool
 (and (or (= committed-count 0) (= committed-count writes))
      (=> (or (not opened) (not covers) (not (capacity writes)) (not same-file)
              (not checked-batch) (distinct inspected pin) (distinct observed pin) (not atom-ok))
          (= committed-count 0))))
(push) (assert (not no-partial)) (check-sat) (pop)
(define-fun stale-head () Bool
 (=> (distinct head pin) (and (not won) (not peer-won) (= final-head head))))
(push) (assert (not stale-head)) (check-sat) (pop)
(push) (assert store-law)
(define-fun changed () Bool
 (and (=> won (and (distinct pin result-rev) (<= 1 (height result-rev) 65536)))
      (=> peer-won (and (distinct pin peer-rev) (<= 1 (height peer-rev) 65536)))))
(push) (assert (not changed)) (check-sat) (pop)
(define-fun linearized () Bool
 (and (not (and won peer-won))
      (= final-head (ite won result-rev (ite peer-won peer-rev head)))
      (= (height final-head) (+ (height head) committed-count (ite peer-won peer-writes 0)))))
(push) (assert (not linearized)) (check-sat) (pop)
(define-fun race () Bool
 (=> (and (= head pin) candidate peer) (and (= won first) (= peer-won (not first)))))
(push) (assert (not race)) (check-sat) (pop)
(define-fun replay-stale () Bool
 (=> won (and (not (compare final-head true)) (not (compare result-rev candidate)))))
(push) (assert (not replay-stale)) (check-sat) (pop)
(pop)

(declare-const moved Bool) (declare-const later Int)
(declare-const retained Bool) (declare-const lookup Int)
(declare-const packed-ok Bool) (declare-const rendered Int) (declare-const body Int)
(declare-const ack-ok Bool) (declare-const data-ok Bool) (declare-const flushed Bool)
(define-fun latest () Int (ite moved later final-head))
(define-fun available () Bool (and retained (= lookup result-rev)))
(define-fun packet () Bool
 (and packed-ok (= rendered p) (<= (* 3 p) body (* 16384 p))))
(define-fun delivered () Bool (and available packet ack-ok data-ok flushed))
(define-fun status () Int
 (ite (not submit) (- 1)
  (ite (not known) 21
   (ite (distinct observed pin) 19
    (ite (not atom-ok) 7 (ite delivered 0 21))))))
(define-fun success () Bool (= status 0))
(define-fun acknowledged () Bool (and won known delivered))
(define-fun exact-success () Bool (= success acknowledged))
(push) (assert (not exact-success)) (check-sat) (pop)
(define-fun ambiguity () Bool
 (and (=> (and submit (not known)) (= status 21))
      (=> (and won (not delivered)) (= status 21))
      (=> (and won (= status 21)) (= committed-count writes))))
(push) (assert (not ambiguity)) (check-sat) (pop)
(define-fun postcondition () Bool
 (=> success (and (= lookup result-rev) (= rendered p) (<= 8 (+ 5 body) 4194309)
                  ack-ok data-ok flushed (= committed-count writes))))
(push) (assert (not postcondition)) (check-sat) (pop)

(declare-fun added-line (Int Int) Int)
(declare-fun packet-header (Int Int Int Int) Int)
(declare-fun ordered-block (Int Int Int) Int)
(declare-fun concatenate (Int Int) Int)
(declare-fun balance-line (Int Int Int) Int)
(declare-fun expanded-actor (Int Int) Int) (declare-fun expanded-cursor (Int Int) Int)
(define-fun emitted () Int
 (concatenate (added-line committed-count 10)
              (concatenate (packet-header 98 1 n rendered)
                           (ordered-block (document lookup) questions rendered))))
(define-fun intended () Int
 (concatenate (added-line writes 10)
              (concatenate (packet-header 98 1 n p) (ordered-block committed-state questions p))))
(define-fun period-law () Bool
 (and (= (expanded-actor questions i) (actor questions slot))
      (= (expanded-cursor questions i) (cursor questions slot))))
(define-fun recover ((rev Int)) Int
 (balance-line (document rev) (actor questions slot) (cursor questions slot)))
(define-fun expected () Int
 (balance-line committed-state (expanded-actor questions i) (expanded-cursor questions i)))
(define-fun advance () Bool
 (=> moved (< (height final-head) (height later))))
(define-fun retained-output () Bool
 (=> (and store-law success)
     (and (= (document lookup) committed-state) (= emitted intended)
          (=> (and expanded-read period-law)
              (and (< slot rendered) (= (recover lookup) expected)
                   (bit mask 0) (<= alo (expanded-actor questions i) ahi))))))
(push) (assert (not retained-output)) (check-sat) (pop)
(define-fun later-revision () Bool
 (=> (and store-law advance moved success expanded-read period-law)
     (and (distinct lookup latest) (not (compare latest true)) (= (recover lookup) expected))))
(push) (assert (not later-revision)) (check-sat) (pop)
(define-fun response-loss () Bool
 (=> (and won (or (not retained) (distinct lookup result-rev) (not packed-ok)
                  (distinct rendered p) (not ack-ok) (not data-ok) (not flushed)))
     (and (= status 21) (not success) (= committed-count writes))))
(push) (assert (not response-loss)) (check-sat) (pop)

(declare-const phase Int) (declare-const action Int)
(declare-const sent Int) (declare-const publications Int)
(define-fun fresh () Int 0)
(define-fun pending () Int 1)
(define-fun done () Int 2)
(define-fun denied () Int 3)
(define-fun reconcile () Int 21)
(define-fun terminal ((s Int)) Bool (or (= s done) (= s denied) (= s reconcile)))
(define-fun explicit-invoke () Bool (= action 1))
(define-fun settle () Bool (and (= phase pending) (= action 2)))
(define-fun issue () Bool (and (= phase fresh) explicit-invoke submit))
(define-fun outcome () Int (ite success done (ite (= status 21) reconcile denied)))
(define-fun transition () Int
 (ite (and (= phase fresh) explicit-invoke) (ite submit pending denied)
      (ite settle outcome phase)))
(define-fun sent-next () Int (+ sent (ite issue 1 0)))
(define-fun published-next () Int (+ publications (ite (and settle won) 1 0)))
(define-fun invariant ((s Int) (attempts Int) (changes Int)) Bool
 (or (and (= s fresh) (= attempts 0) (= changes 0))
     (and (= s pending) submit (= attempts 1) (= changes 0))
     (and (= s denied) (<= 0 attempts 1) (= changes 0))
     (and (= s done) (= attempts 1) (= changes 1))
     (and (= s reconcile) (= attempts 1) (<= 0 changes 1))))
(define-fun reachable () Bool (invariant phase sent publications))
(define-fun unchanged () Bool
 (and (= transition phase) (= sent-next sent) (= published-next publications)))
(define-fun init () Bool (invariant fresh 0 0))
(push) (assert (not init)) (check-sat) (pop)
(define-fun induction () Bool
 (=> reachable (invariant transition sent-next published-next)))
(push) (assert (not induction)) (check-sat) (pop)
(define-fun single-submission () Bool
 (=> reachable (and (<= 0 publications published-next sent-next 1)
                    (<= sent sent-next) (=> (= sent 1) (not issue))
                    (=> issue (and (= phase fresh) (= sent 0) (= transition pending))))))
(push) (assert (not single-submission)) (check-sat) (pop)
(define-fun absorbing () Bool (=> (terminal phase) unchanged))
(push) (assert (not absorbing)) (check-sat) (pop)
(define-fun reconcile-only () Bool
 (=> (and reachable settle (or (not known) (and won (not delivered))))
     (and (= transition reconcile) (= sent-next 1) (= published-next (ite won 1 0)))))
(push) (assert (not reconcile-only)) (check-sat) (pop)
(define-fun pure () Bool (or (= action 101) (= action 102)))
(define-fun decode-only () Bool (or (= action 99) (= action 100)))
(define-fun automatic () Bool (or (= action 78) (= action 3)))
(define-fun no-dispatch () Bool (=> (or pure decode-only automatic) unchanged))
(push) (assert (not no-dispatch)) (check-sat) (pop)
(define-fun no-fallback () Bool
 (=> (and reachable (= phase pending) explicit-invoke) unchanged))
(push) (assert (not no-fallback)) (check-sat) (pop)
(define-fun settlement () Bool
 (=> (and reachable settle)
     (and (terminal transition) (= (= transition done) (and won known delivered))
          (=> (= transition denied) (not won)))))
(push) (assert (not settlement)) (check-sat) (pop)
(define-fun publication-step () Bool
 (=> (and reachable (> published-next publications))
     (and settle submit (= observed pin) (= sent-next 1)
          (or (= transition done) (= transition reconcile)))))
(push) (assert (not publication-step)) (check-sat) (pop)
(define-fun replay-guard () Bool
 (=> (and store-law advance won)
     (and (not (compare latest candidate))
          (not (bound 101 latest frame batch questions)))))
(push) (assert (not replay-guard)) (check-sat) (pop)

(define-fun mutant-off-by-one () Bool
 (and legal (= p 256) (= n 257) (= (route 101) 78) (not opened)))
(push) (assert mutant-off-by-one) (check-sat) (pop)
(define-fun mutant-ignore-width () Bool
 (and legal (= p 257) (= n 65536) (= (view 102) (view 79)) (not selects)))
(push) (assert mutant-ignore-width) (check-sat) (pop)
(define-fun unsigned () Bool
 (and host-program (= mode 101) (= words 10) legal canonical selects covers
      (= inspected pin) (capacity writes) same-file checked-batch))
(define-fun mutant-reuse-legacy-tag () Bool
 (and unsigned (bound 78 pin frame batch questions) (not submit)))
(push) (assert mutant-reuse-legacy-tag) (check-sat) (pop)
(define-fun mutant-repin () Bool
 (and unsigned (distinct signed-pin pin) (bound mode signed-pin frame batch questions) (not submit)))
(push) (assert mutant-repin) (check-sat) (pop)
(define-fun mutant-substitute-frame () Bool
 (and unsigned (distinct signed-frame frame) (bound mode pin signed-frame batch questions) (not submit)))
(push) (assert mutant-substitute-frame) (check-sat) (pop)
(define-fun mutant-ignore-expanded-reads () Bool
 (and unsigned (distinct signed-questions questions) (bound mode pin frame batch signed-questions) (not submit)))
(push) (assert mutant-ignore-expanded-reads) (check-sat) (pop)
(define-fun mutant-ignore-expanded-writes () Bool
 (and unsigned (distinct signed-batch batch) (bound mode pin frame signed-batch questions) (not submit)))
(push) (assert mutant-ignore-expanded-writes) (check-sat) (pop)
(define-fun mutant-wrong-binary () Bool
 (and (not host-program) (= mode 101) (= words 10) transcript-match legal canonical selects covers (not opened)))
(push) (assert mutant-wrong-binary) (check-sat) (pop)
(define-fun mutant-allow-oversize () Bool
 (and program-valid canonical selects (= bytes 65537) (= writes 1) transcript-match (not legal)))
(push) (assert mutant-allow-oversize) (check-sat) (pop)
(define-fun read-case () Bool
 (and opened host-scope (= need 5) (= first-actor 1) (= last-actor 2)
      (= alo 1) (= writes 1) (= peak 1) (= debit 1) (<= 1 cash) (<= 1 step)
      expanded-read (= (actor questions slot) 2)))
(define-fun mutant-mask-write-only () Bool
 (and read-case (= mask 4) (= ahi 2) (not covers)))
(push) (assert mutant-mask-write-only) (check-sat) (pop)
(define-fun mutant-actors-write-only () Bool
 (and read-case (= mask 5) (= ahi 1) (not covers)))
(push) (assert mutant-actors-write-only) (check-sat) (pop)
(define-fun mutant-check-peak-only () Bool
 (and opened host-scope (= need 5) (= mask 5) (<= alo first-actor last-actor ahi)
      (= writes count 2) (= peak step cash 1) (= debit 2) (not covers)))
(push) (assert mutant-check-peak-only) (check-sat) (pop)
(define-fun mutant-partial-append () Bool
 (and opened covers (= inspected pin) same-file checked-batch (= (height pin) 65535)
      (= writes 2) (= committed-count 0) (not submit)))
(push) (assert mutant-partial-append) (check-sat) (pop)
(define-fun mutant-stale-precheck () Bool
 (and store-law candidate peer (= head pin) (not first) known peer-won
      (= inspected pin) (distinct observed pin) (not won) (= status 19)))
(push) (assert mutant-stale-precheck) (check-sat) (pop)
(define-fun mutant-two-winners () Bool
 (and store-law candidate peer (= head pin) first (= (+ (height pin) writes) 65536)
      (compare head peer) won (not peer-won)))
(push) (assert mutant-two-winners) (check-sat) (pop)
(define-fun mutant-replay-published () Bool
 (and store-law won (compare head candidate) (not (compare final-head candidate))))
(push) (assert mutant-replay-published) (check-sat) (pop)
(define-fun mutant-read-latest () Bool
 (and store-law advance moved success expanded-read period-law
      (= p 256) (= n 65536) (= i 65535) (= slot 255)
      (distinct (recover latest) expected) (= (recover lookup) expected)))
(push) (assert mutant-read-latest) (check-sat) (pop)
(define-fun mutant-read-before-write () Bool
 (and store-law success expanded-read period-law (distinct (recover pin) expected)))
(push) (assert mutant-read-before-write) (check-sat) (pop)
(define-fun mutant-lose-ack () Bool
 (and store-law success (distinct emitted (ordered-block committed-state questions p))))
(push) (assert mutant-lose-ack) (check-sat) (pop)
(define-fun mutant-ignore-cursor () Bool
 (and store-law success expanded-read period-law (= (cursor questions slot) 0)
      (distinct (balance-line committed-state (actor questions slot) (- 1)) expected)))
(push) (assert mutant-ignore-cursor) (check-sat) (pop)
(define-fun after-commit () Bool (and store-law reachable settle won known (= status 21)))
(define-fun mutant-reopen-missing () Bool
 (and after-commit (not retained) ack-ok data-ok flushed packet (= transition reconcile)))
(push) (assert mutant-reopen-missing) (check-sat) (pop)
(define-fun mutant-pack-fallback () Bool
 (and after-commit available (not packed-ok) (= transition reconcile) (= published-next 1)))
(push) (assert mutant-pack-fallback) (check-sat) (pop)
(define-fun mutant-retry-after-ack () Bool
 (and after-commit available packet ack-ok (not data-ok) (= transition reconcile)))
(push) (assert mutant-retry-after-ack) (check-sat) (pop)
(define-fun mutant-retry-after-flush () Bool
 (and after-commit available packet ack-ok data-ok (not flushed) (= transition reconcile)))
(push) (assert mutant-retry-after-flush) (check-sat) (pop)
(define-fun uncertain () Bool (and reachable settle store-law (not known) (= transition reconcile)))
(push) (assert (and uncertain won (= published-next 1))) (check-sat) (pop)
(push) (assert (and uncertain (not won) (= published-next 0))) (check-sat) (pop)
(define-fun mutant-resubmit () Bool
 (and reachable (= phase reconcile) (= publications 1) explicit-invoke submit
      (= sent-next 1) (= published-next 1) unchanged))
(push) (assert mutant-resubmit) (check-sat) (pop)
(define-fun mutant-replay-dispatch () Bool
 (and reachable (= phase fresh) decode-only submit (not issue) unchanged))
(push) (assert mutant-replay-dispatch) (check-sat) (pop)
(define-fun mutant-automatic-legacy () Bool
 (and reachable (= phase reconcile) (= action 78) submit unchanged (= sent-next 1)))
(push) (assert mutant-automatic-legacy) (check-sat) (pop)
(define-fun mutant-reject-exact-cap () Bool
 (and reachable (= phase fresh) explicit-invoke store-law success
      (= n 258) (= p 256) (= (height result-rev) 65536) issue (= transition pending)))
(push) (assert mutant-reject-exact-cap) (check-sat) (pop)
