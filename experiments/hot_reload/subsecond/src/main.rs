//! A small service that keeps its counter while `dx serve --hotpatch` replaces the code of `step`.
//! `cargo run` runs it as a normal program.
use dioxus_devtools::subsecond;

#[derive(Default)]
struct State {
    count: u64,
    log: Vec<String>,
}

fn step(state: &mut State) -> String {
    state.count += 1;
    state.log.push(format!("entry {}", state.count));
    serde_json::json!({ "version": "v1", "count": state.count, "log": state.log.len() }).to_string()
}

#[tokio::main]
async fn main() {
    // Like `connect_subsecond`, but says what happened to each patch.
    dioxus_devtools::connect(|msg| {
        let dioxus_devtools::DevserverMsg::HotReload(msg) = msg else { return };
        let Some(table) = msg.jump_table else { return };
        let n_fns = table.map.len();
        println!("patch for {:?}: {n_fns} functions, {:?}", msg.for_pid, unsafe { subsecond::apply_patch(table) });
    });
    let mut state = State::default();
    println!("start pid {}", std::process::id());
    loop {
        // Not `subsecond::call(|| step(&mut state))`: subsecond 0.7.10 takes a closure as large as a pointer for a function pointer
        // and then keeps calling the old code, without an error.
        let line = subsecond::HotFn::current(step).call((&mut state,));
        println!("{} {line}", std::time::SystemTime::UNIX_EPOCH.elapsed().expect("time").as_millis());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}
