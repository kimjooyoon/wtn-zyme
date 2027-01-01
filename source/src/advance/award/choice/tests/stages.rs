use super::super::super::tests as fixtures;
use super::*;
use crate::advance::image;

#[test]
fn same_image_cannot_hide_object_drift_or_a_missing_run() -> Result<()> {
    for mode in ["floor", "pair", "order"] {
        for digest in ["d", "e"] {
            let mut rs = [record(1), record(2)];
            assert!(current(&rs).is_err());
            for (i, r) in rs.iter_mut().enumerate() {
                fixtures::with_parts(&mut r.build);
                fixtures::with_object(
                    &mut r.build,
                    &r.origin[0],
                    if i == 0 { "d" } else { digest },
                );
            }
            current(&rs)?;
            assert_ne!(rs[0].build[4][3], rs[1].build[4][3]);
            let out = report(rs, &"b".repeat(64), &json!("arm64_linux"), mode)?;
            assert_eq!(out["compiler_object_match"], digest == "d");
            assert_eq!(out["candidate"].is_string(), digest == "d");
            if digest == "e" {
                assert_eq!(
                    page(out, None)?["hold"],
                    json!(["build", ["compiler_object"]])
                );
            }
        }
    }
    Ok(())
}

#[test]
fn only_exact_current_stages_can_select() -> Result<()> {
    for mode in ["floor", "pair", "order"] {
        let mut rs = [record(1), record(2)];
        for r in &mut rs {
            fixtures::with_parts(&mut r.build);
            fixtures::with_object(&mut r.build, &r.origin[0], "d");
        }
        current(&rs)?;
        let r = &mut rs[1];
        let trace = json!([image::inputs::input_id()?, [4096, "1".repeat(64)]]);
        image::attach(
            &mut r.build,
            &r.origin[0],
            1024,
            json!("d".repeat(64)),
            &trace,
        )?;
        current(&rs)?;
        let out = report(rs, &"c".repeat(64), &json!("arm64_linux"), mode)?;
        assert!(out["candidate"].is_null());
        assert_eq!(out["drift"], json!(["llvm_bitcode"]));
        assert_eq!(out["compiler_object_match"], true);
        assert_eq!(out["llvm_bitcode_match"], false);
        assert_eq!(out["promote"], false);
        let p = page(out, None)?;
        assert_eq!(p["hold"], json!(["build", ["llvm_bitcode"]]));
        assert_eq!(p["authority"], json!([]));
    }
    Ok(())
}

#[test]
fn legacy_object_can_only_be_read() -> Result<()> {
    let mut rs = [record(1), record(2)];
    for r in &mut rs {
        fixtures::with_parts(&mut r.build);
        fixtures::with_object(&mut r.build, &r.origin[0], "d");
        let trace = r.build[4].as_array_mut().unwrap();
        trace.pop();
        trace[0] = json!(1);
        let id = image::binding(&r.build, &r.origin[0], 1024, &r.build[4][2])?;
        r.build[4][3] = json!(id);
        image::verify_object(&r.build, &r.origin[0])?;
    }
    assert!(current(&rs).is_err());
    Ok(())
}
