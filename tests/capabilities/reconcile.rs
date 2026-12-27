mod reconcile {
    use super::*;
    use wtn_zyme::recovery::{reconcile, replay_images};

    fn batch() -> Value {
        let (h,q,t,mut p) = sample();
        let seal = replay_images(b"input", b"input", b"input");
        p["revision"] = seal[0].clone();
        let binding = json!([h,seal[0]]);
        let obs = json!(["buy","after_commit",null]);
        let read = Review::compile(&h,&q).unwrap().resume(&t,&obs).unwrap();
        let anchor = evidence(&h,&q,&t,&p);
        let events = json!([[0,obs,[]],[1,obs],[0,obs,[read]],[1,obs,[]]]);
        json!([73,binding,[[q,t],[q,t]],events,binding,seal,[[read,anchor,p,{},null]]])
    }

    #[test]
    fn pinned_purchase_output_matches_every_scalar_projection_and_restarts() {
        let mut a = fresh();
        let def = all(&mut a,json!(["show","reconcile_batch"]));
        assert_eq!(def[1]["wire"][0],73);
        let mut f = batch();
        let mut saved = Value::Null;
        for followup in [json!({}),json!({"earnings_error":"x"}),json!({"next_error":1}),
            json!({"earnings_error":null,"next_error":false}),Value::Null] {
            f[6][0][3] = followup.clone();
            f[6][0][4] = saved.clone();
            let result = fresh().request(&f).unwrap();
            assert_eq!(result[0],73);
            assert_eq!(result[1],f[1]);
            assert_eq!(result[2].as_array().unwrap().len(),1);
            assert_eq!(result[3],json!([null,0,0,null]));
            assert_eq!(result[4],json!({"authority":[],"dispatch":false,"retry":false}));
            let row = &result[2][0];
            let args = json!([f[1][0],f[2][0][0],f[2][0][1],f[6][0][1],f[6][0][2]]);
            let run = |k:&str, extra:Option<&Value>| {
                let mut args = args.clone();
                if let Some(v) = extra {
                    args.as_array_mut().unwrap().push(v.clone());
                }
                Agent::preview_task(&json!(k),&args).unwrap()
            };
            assert_eq!(row[0],run("receipt_join",None)[0]);
            assert_eq!(row[1],run("receipt_status",None)[0]);
            assert_eq!(row[1]["reported"],"paid");
            assert_eq!(row[1]["content"],"unchecked");
            assert_eq!(row[2],json!(&run("receipt_rows",None).as_array().unwrap()[1..]));
            assert_eq!(row[3],run("receipt_errors",Some(&followup))[0]["diagnostics"]);
            assert_eq!(row[4],run("receipt_replay",Some(&saved))[0]["record"]);
            if saved.is_null() {
                saved = row[4].clone();
                assert!(saved.is_string());
            }
            assert_eq!(row[4],saved);
        }
        f[6][0][4] = json!("b".repeat(64));
        assert!(reconcile(&f).unwrap()[2][0].is_null());
    }

    #[test]
    fn bad_purchase_evidence_is_local_but_mixed_heads_stop_the_whole_join() {
        let mut f = batch();
        let mut other = f[2][0][0].clone();
        other[1]["offers"][1] = json!("# other");
        let lines = other[1]["offers"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect::<Vec<_>>();
        other[1]["quote_id"] = hex::encode(Sha256::digest(format!("wtn quote v2\n0\n{}",lines.join("\n")))).into();
        let review = Review::compile(&f[1][0],&other).unwrap();
        let t = review.ticket();
        let read = review.resume(&t,&f[3][1][1]).unwrap();
        let mut p = f[6][0][2].clone();
        p["purchase"]["quote_id"] = other[1]["quote_id"].clone();
        p["purchase"]["payment"] = json!("not_paid");
        p["positions"][1] = json!("offered");
        let r = json!([read,evidence(&f[1][0],&other,&t,&p),p,{},null]);
        f[6].as_array_mut().unwrap().push(r);
        f[2][0] = json!([other,t]);
        f[3][2].as_array_mut().unwrap().pop();
        let good = reconcile(&f).unwrap();
        assert_eq!(good[3],json!([null,0,1,null]));
        assert_eq!(good[2][1][1]["reported"],"not_paid");
        assert!(good[2][1][4].is_null());
        for (path,v) in [
            ("/6/0/2/positions",json!([0,0])),
            ("/6/0/2/rows/0/1",json!(0)),
            ("/6/0/2/rows/0/2",json!(2)),
            ("/6/0/2/purchase/orders",json!(4)),
            ("/6/0/2/purchase/retry_payment",json!(true)),
            ("/6/0/2/purchase/content",json!("used")),
        ] {
            let mut b = f.clone();
            *b.pointer_mut(path).unwrap() = v;
            b[6][0][1] = evidence(&b[1][0],&b[2][1][0],&b[2][1][1],&b[6][0][2]);
            let out = reconcile(&b).unwrap();
            assert!(out[2][0].is_null());
            assert_eq!(out[2][1],good[2][1]);
        }
        let mut swapped = f.clone();
        swapped[6].as_array_mut().unwrap().swap(0,1);
        assert!(reconcile(&swapped).is_err());
        for (path,v) in [
            ("/4/0/1",json!("other")),
            ("/4/1",json!("e".repeat(64))),
            ("/5/0",json!("e".repeat(64))),
            ("/5/1",json!([1,0])),
            ("/6/0/0/name",json!("buy")),
            ("/6/1/2/revision",json!("e".repeat(64))),
            ("/6/1/3",json!("x".repeat(1<<18))),
            ("/6",json!([])),
        ] {
            let mut b = f.clone();
            *b.pointer_mut(path).unwrap() = v;
            assert!(reconcile(&b).is_err(),"{path}");
        }
    }

    #[test]
    fn replay_quarantine_precedes_every_confirmation() {
        let mut f = batch();
        for (a,b,first) in [
            (&b"inputs"[..],&b"input"[..], [0,5]),
            (b"input",b"in",[1,2]),
            (b"inout",b"input!",[0,2]),
            (b"infut",b"imp",[1,1]),
            (b"inc",b"iny",[0,2]),
        ] {
            f[5] = replay_images(b"input",a,b);
            assert_eq!(f[5][1],json!(first));
            assert_eq!(reconcile(&f),Err((31,5)));
        }
        f[5] = replay_images(b"input",b"input",b"input");
        let original = f[3][1].clone();
        f[3] = json!(vec![original;4096]);
        let out = reconcile(&f).unwrap();
        assert_eq!(out[2].as_array().unwrap().len(),1);
        assert_eq!(out[3],json!(vec![0;4096]));
    }
}
