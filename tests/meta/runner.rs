#[test]
fn paired_checks_share_the_generated_main_push_host() {
    let mut agent=Agent::open(None).unwrap();
    let mut workflow=|mode| {
        let request=agent.request(&json!([30,mode])).unwrap();
        agent.request(&request).unwrap()[3].clone()
    };
    let check=workflow(2);
    assert_eq!(check["on"],json!({"push":{"branches":["native/check"]}}));
    let host=|v:Value| v["jobs"]["host"]["steps"][1]["env"]["ZYME_HOST"].clone();
    assert_eq!(host(workflow(1)),"${{ inputs.runner || 'auto' }}");
    assert_eq!(host(check),"${{ inputs.runner || 'auto' }}");
    assert_eq!(host(workflow(3)),"${{ inputs.runner || 'ubuntu-24.04-arm' }}");
}

#[test]
fn main_job_only_guides_runner_placement() {
    let mut a = Agent::open(None).unwrap();
    let flag=a.request(&json!([52,{"call":"find","args":["show","check_runner"],"remaining":8192,"tokens":512}])).unwrap();
    assert_eq!(flag[1]["data"][0][1], "check_runner");
    let mut q=flag[1]["next"].clone();
    q["remaining"]=flag[1]["left"].clone();
    q["tokens"]=json!(384);
    let tail=a.request(&json!([52,q])).unwrap();
    let spec=&tail[1]["data"][0];
    assert_eq!(spec["push"],json!(["native/check","ubuntu-24.04-arm"]));
    assert_eq!(spec["measurements_reused"],false);
    assert_eq!(spec["authority"],json!([]));
    assert!(tail[1].get("next").is_none());
    let rev = "b".repeat(40);
    let sample = json!([rev, 32, 1, 125, "ubuntu-24.04-arm", 1, 5, 124, 136]);
    let base = json!([55, 10, [rev, 40, 3600], sample]);
    assert_eq!(
        a.request(&base).unwrap(),
        json!([55, 10, 0, 119, 3599, "ubuntu-24.04-arm", false, false])
    );
    for (ptr, value, reason) in [
        ("/2/0", json!("c".repeat(40)), 1),
        ("/2/1", json!(32), 2),
        ("/2/2", json!(135), 2),
        ("/2/2", json!(3601), 3),
        ("/3/4", json!("macos-15"), 4),
        ("/3/7", json!(125), 5),
    ] {
        let mut q = base.clone();
        *q.pointer_mut(ptr).unwrap() = value;
        let v = a.request(&q).unwrap();
        assert_eq!(v[2], reason);
        assert_eq!(
            &v.as_array().unwrap()[5..],
            &[Value::Null, json!(false), json!(false)]
        );
    }
    for (ptr, value) in [
        ("/2/0", json!("0".repeat(40))),
        ("/3/4", json!("linux")),
        ("/3/1", json!(0)),
        ("/3/2", json!(0)),
        ("/3/3", json!(0)),
        ("/3/5", json!(6)),
        ("/3/7", json!(4)),
        ("/3/8", json!(123)),
    ] {
        let mut q = base.clone();
        *q.pointer_mut(ptr).unwrap() = value;
        assert!(a.request(&q).is_err(), "{ptr}");
    }
}
