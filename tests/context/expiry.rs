use serde_json::{Value, json};
use wtn_zyme::Agent;

fn page(agent: &mut Agent, mut query: Value) -> Value {
    query["remaining"] = json!(8192);
    query["tokens"] = json!(4096);
    let mut reply = agent.request(&json!([52, query])).unwrap();
    assert_eq!(reply[0], 52);
    reply[1].take()
}

fn compile_add(agent: &mut Agent, value: u64) -> u32 {
    let reply = page(
        agent,
        json!({"call":"compile","args":[["arg",0],["const",value],["add",0,1]],"take":0}),
    );
    assert_eq!(reply["n"], 1, "{reply}");
    assert!(reply.get("data").is_none());
    u32::try_from(reply["ref"].as_u64().unwrap()).unwrap()
}

fn get(agent: &mut Agent, id: u32) -> Value {
    page(agent, json!({"get":id}))
}

fn run(agent: &mut Agent, id: u32) -> Value {
    page(agent, json!({"call":"run","ref":id,"args":[[11]]}))
}

#[test]
fn cold_start_and_program_expire_one_regular_response_apart() {
    let mut a = Agent::open(None).unwrap();
    let cold = a.request(&json!([52])).unwrap();
    assert_eq!(cold[1]["data"], json!(["find"]));
    assert_eq!(cold[1]["ref"], 1);
    let id = compile_add(&mut a, 3);
    assert_eq!(id, 2);
    let image = a.program_image(id).unwrap();
    for n in 1..=8 {
        let empty = page(&mut a, json!({"take":0}));
        assert_eq!(empty["ref"], id + n, "{empty}");
        assert!(empty.get("data").is_none());
        if n == 6 {
            assert_eq!(get(&mut a, 1)["data"], cold[1]["data"]);
        }
        if n == 7 {
            assert_eq!(get(&mut a, 1)["fault"], "reference");
            assert_eq!(get(&mut a, id)["data"][0]["arity"], 1);
            assert_eq!(a.program_image(id).unwrap(), image);
            assert_eq!(
                a.program_batch(id, &11u64.to_le_bytes()).unwrap(),
                14u64.to_le_bytes()
            );
        }
    }
    assert_eq!(a.program_image(id), Err((36, 0)));
    assert_eq!(get(&mut a, id)["fault"], "reference");
    assert_eq!(run(&mut a, id)["fault"], "reference");
    assert_eq!(get(&mut a, id + 1)["data"], json!(["find", "compile"]));
}

#[test]
fn match_and_find_share_two_slots_without_aging_programs() {
    let mut a = Agent::open(None).unwrap();
    let id = compile_add(&mut a, 7);
    let search = json!({"call":"task","args":["match","choice"]});
    for n in 1..=10 {
        let hit = page(&mut a, search.clone());
        assert_eq!(hit["ref"], id + n, "{hit}");
        assert_eq!(
            hit["data"][0],
            json!(["exact_name", "choice", ["needs", "choice"]])
        );
    }
    assert_eq!(get(&mut a, id + 8)["fault"], "reference");
    assert_eq!(get(&mut a, id + 9)["data"][0][0], "exact_name");
    let find = page(
        &mut a,
        json!({"call":"find","args":["show","session_start"]}),
    );
    assert_eq!(find["ref"], id + 11, "{find}");
    assert_eq!(find["data"][0][1], "session_start");
    assert_eq!(find["data"][1]["entry"], json!([52]));
    assert_eq!(get(&mut a, id + 9)["fault"], "reference");
    assert_eq!(get(&mut a, id + 10)["data"][0][1], "choice");
    assert_eq!(get(&mut a, id + 11)["data"], find["data"]);
    let next = page(&mut a, json!({"call":"find","args":["show","tool_match"]}));
    assert_eq!(next["ref"], id + 12, "{next}");
    assert_eq!(next["data"][0][1], "tool_match");
    assert_eq!(get(&mut a, id + 10)["fault"], "reference");
    for _ in 0..7 {
        assert_eq!(run(&mut a, id)["data"], json!([[18]]));
    }
    assert_eq!(get(&mut a, id + 11)["data"], find["data"]);
    assert_eq!(get(&mut a, id + 12)["data"], next["data"]);
    assert_eq!(run(&mut a, id)["data"], json!([[18]]));
    assert_eq!(run(&mut a, id)["fault"], "reference");
}

#[test]
fn equal_handle_numbers_resolve_only_in_their_own_session() {
    let mut a = Agent::open(None).unwrap();
    let mut b = Agent::open(None).unwrap();
    let id = compile_add(&mut a, 2);
    assert_eq!(get(&mut b, id)["fault"], "reference");
    assert_eq!(run(&mut b, id)["fault"], "reference");
    assert_eq!(compile_add(&mut b, 9), id);
    assert_eq!(run(&mut a, id)["data"], json!([[13]]));
    assert_eq!(run(&mut b, id)["data"], json!([[20]]));
    for _ in 0..7 {
        assert_eq!(run(&mut a, id)["data"], json!([[13]]));
    }
    assert_eq!(get(&mut a, id)["fault"], "reference");
    assert_eq!(run(&mut b, id)["data"], json!([[20]]));
}
