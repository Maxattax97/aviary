//! Explicit tmux integration checks for multi-page selection wrapping.
use serde_json::{json, Value};
use std::{
    error::Error,
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

struct Fixture {
    service: Child,
    socket: PathBuf,
    directory: PathBuf,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = Command::new("tmux")
            .arg("-S")
            .arg(&self.socket)
            .arg("kill-server")
            .output();
        let _ = self.service.kill();
        let _ = self.service.wait();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}
fn call(address: &str, op: Value) -> TestResult<Value> {
    let context = zmq::Context::new();
    let socket = context.socket(zmq::DEALER)?;
    socket.set_linger(0)?;
    socket.set_rcvtimeo(10_000)?;
    socket.connect(&format!("tcp://{address}"))?;
    socket.send(
        json!({"version":2,"correlation":"test","operation":op})
            .to_string()
            .as_bytes(),
        0,
    )?;
    let response: Value = serde_json::from_slice(&socket.recv_bytes(0)?)?;
    let result = response.get("result").ok_or("missing result")?;
    if let Some(error) = result.get("error") {
        return Err(format!("service rejected operation: {error}").into());
    }
    Ok(result.clone())
}
fn tmux(socket: &Path, args: &[&str]) -> TestResult<String> {
    let output = Command::new("tmux")
        .arg("-f")
        .arg("/dev/null")
        .arg("-S")
        .arg(socket)
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(format!("tmux failed: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}
fn wait_for(socket: &Path, needle: &str) -> TestResult<()> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let screen = tmux(socket, &["capture-pane", "-p", "-t", "aviary:"])?;
        if screen.contains(needle) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("missing {needle:?} in terminal: {screen}").into());
        }
        thread::sleep(Duration::from_millis(30));
    }
}

#[test]
#[ignore = "requires tmux and loopback; run explicitly"]
fn reverse_wrap_crosses_real_queue_pages_without_answering() -> TestResult<()> {
    let directory = std::env::temp_dir().join(format!("aviary-paging-tmux-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    drop(listener);
    std::fs::create_dir_all(&directory)?;
    let database = directory.join("state.sqlite");
    let service = Command::new(env!("CARGO_BIN_EXE_aviary"))
        .arg("serve")
        .arg(&database)
        .arg(&address)
        .stderr(Stdio::null())
        .spawn()?;
    let fixture = Fixture {
        service,
        socket: directory.join("tmux.sock"),
        directory,
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(&address).is_err() {
        if Instant::now() >= deadline {
            return Err("service did not start".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut ids = Vec::new();
    for number in 0..12 {
        let result = call(
            &address,
            json!({"op":"submit","request":{
                "identity":format!("wrap-{number}"), "agent":"agent", "question":format!("Wrap target {number:02}"),
                "options":[], "context":"x".repeat(120_000)
            }}),
        )?;
        ids.push(result["id"].as_i64().ok_or("missing id")?);
    }
    let page = call(
        &address,
        json!({"op":"grouped_decision_queue","offset":0,"include_seen":true}),
    )?;
    assert!(
        page["next_offset"].as_u64().is_some(),
        "fixture must cross a service page"
    );
    tmux(
        &fixture.socket,
        &[
            "new-session",
            "-d",
            "-s",
            "aviary",
            "-x",
            "100",
            "-y",
            "30",
            env!("CARGO_BIN_EXE_aviary"),
            "tui",
            &address,
        ],
    )?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[0]))?;
    tmux(
        &fixture.socket,
        &["send-keys", "-t", "aviary:", "Tab", "Up"],
    )?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[11]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Down"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[0]))?;
    for id in ids {
        assert!(call(&address, json!({"op":"get","id":id}))?["answer"].is_null());
    }
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "q"])?;
    Ok(())
}

#[test]
#[ignore = "requires tmux and loopback; run explicitly"]
fn search_wrap_crosses_cursor_pages_without_opening_or_answering() -> TestResult<()> {
    let directory =
        std::env::temp_dir().join(format!("aviary-search-wrap-tmux-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    drop(listener);
    std::fs::create_dir_all(&directory)?;
    let database = directory.join("state.sqlite");
    let service = Command::new(env!("CARGO_BIN_EXE_aviary"))
        .arg("serve")
        .arg(&database)
        .arg(&address)
        .stderr(Stdio::null())
        .spawn()?;
    let fixture = Fixture {
        service,
        socket: directory.join("tmux.sock"),
        directory,
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(&address).is_err() {
        if Instant::now() >= deadline {
            return Err("service did not start".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut ids = Vec::new();
    for number in 0..27 {
        let result = call(
            &address,
            json!({"op":"submit","request":{
                "identity":format!("search-wrap-{number}"),"agent":"agent",
                "question":format!("needle-{number:02}"),"options":[]
            }}),
        )?;
        ids.push(result["id"].as_i64().ok_or("missing id")?);
    }
    let first = call(&address, json!({"op":"search_records","query":"needle"}))?;
    assert!(
        first["next_after"].is_object(),
        "fixture must span search pages"
    );
    tmux(
        &fixture.socket,
        &[
            "new-session",
            "-d",
            "-s",
            "aviary",
            "-x",
            "100",
            "-y",
            "30",
            env!("CARGO_BIN_EXE_aviary"),
            "tui",
            &address,
        ],
    )?;
    wait_for(&fixture.socket, "Decision #")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "/"])?;
    wait_for(&fixture.socket, "Search records:")?;
    tmux(
        &fixture.socket,
        &["send-keys", "-t", "aviary:", "needle", "Enter"],
    )?;
    wait_for(&fixture.socket, "> Decision agent: needle-00")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Up"])?;
    wait_for(&fixture.socket, "> Decision agent: needle-26")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Down"])?;
    wait_for(&fixture.socket, "> Decision agent: needle-00")?;
    // Stop only the disposable service to hold the next page read in flight.
    // Fixture::drop still kills and reaps it if an assertion fails.
    assert!(Command::new("kill")
        .args(["-STOP", &fixture.service.id().to_string()])
        .status()?
        .success());
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Up"])?;
    wait_for(
        &fixture.socket,
        "Finding last result; press any key to stop.",
    )?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "x"])?;
    wait_for(&fixture.socket, "Searching...")?;
    assert!(Command::new("kill")
        .args(["-CONT", &fixture.service.id().to_string()])
        .status()?
        .success());
    wait_for(&fixture.socket, "> Decision agent: needle-00")?;
    for id in ids {
        assert!(call(&address, json!({"op":"get","id":id}))?["answer"].is_null());
    }
    tmux(
        &fixture.socket,
        &["send-keys", "-t", "aviary:", "Escape", "q"],
    )?;
    Ok(())
}

#[test]
#[ignore = "requires tmux and loopback; run explicitly"]
fn work_lists_wrap_across_pages_with_matching_detail() -> TestResult<()> {
    let directory =
        std::env::temp_dir().join(format!("aviary-work-wrap-tmux-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    drop(listener);
    std::fs::create_dir_all(&directory)?;
    let database = directory.join("state.sqlite");
    let service = Command::new(env!("CARGO_BIN_EXE_aviary"))
        .arg("serve")
        .arg(&database)
        .arg(&address)
        .stderr(Stdio::null())
        .spawn()?;
    let fixture = Fixture {
        service,
        socket: directory.join("tmux.sock"),
        directory,
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(&address).is_err() {
        if Instant::now() >= deadline {
            return Err("service did not start".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut shared_ids = Vec::new();
    for number in 0..101 {
        let shared = call(
            &address,
            json!({"op":"submit_work","work":{
            "identity":format!("wrap-shared-{number}"),"body":format!("shared-detail-{number:03}")}}),
        )?;
        shared_ids.push(shared["id"].as_i64().ok_or("missing work id")?);
        call(
            &address,
            json!({"op":"report_independent_work","identity":format!("wrap-report-{number}"),
            "work_key":format!("independent-{number:03}"),"description":format!("independent-detail-{number:03}"),"update":"working"}),
        )?;
    }
    assert!(call(&address, json!({"op":"shared_work_reports_page"}))?["next_offset"].is_u64());
    assert!(call(&address, json!({"op":"independent_work_page"}))?["next_offset"].is_u64());
    tmux(
        &fixture.socket,
        &[
            "new-session",
            "-d",
            "-s",
            "aviary",
            "-x",
            "100",
            "-y",
            "30",
            env!("CARGO_BIN_EXE_aviary"),
            "tui",
            &address,
        ],
    )?;
    wait_for(&fixture.socket, "No decisions")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "v"])?;
    wait_for(&fixture.socket, "Pending decisions")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "s"])?;
    wait_for(&fixture.socket, "shared-detail-000")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Up"])?;
    wait_for(
        &fixture.socket,
        &format!("> unknown · unknown #{} shared-detail-100", shared_ids[100]),
    )?;
    wait_for(&fixture.socket, "shared-detail-100\nOwners:")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Down"])?;
    wait_for(
        &fixture.socket,
        &format!("> unknown · unknown #{} shared-detail-000", shared_ids[0]),
    )?;
    assert!(Command::new("kill")
        .args(["-STOP", &fixture.service.id().to_string()])
        .status()?
        .success());
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Up"])?;
    wait_for(
        &fixture.socket,
        "Finding last work item; press any key to stop.",
    )?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "x"])?;
    wait_for(&fixture.socket, "Loading work...")?;
    assert!(Command::new("kill")
        .args(["-CONT", &fixture.service.id().to_string()])
        .status()?
        .success());
    wait_for(
        &fixture.socket,
        &format!("> unknown · unknown #{} shared-detail-000", shared_ids[0]),
    )?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "i"])?;
    wait_for(&fixture.socket, "independent-detail-000")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Up"])?;
    wait_for(
        &fixture.socket,
        "> unknown · fresh @independent-100 independent-detail-100",
    )?;
    wait_for(&fixture.socket, "independent-detail-100\nOwners:")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Down"])?;
    wait_for(
        &fixture.socket,
        "> unknown · fresh @independent-000 independent-detail-000",
    )?;
    assert_eq!(
        call(
            &address,
            json!({"op":"shared_work_reports_page","offset":100})
        )?["items"]
            .as_array()
            .ok_or("missing shared page")?
            .len(),
        1
    );
    assert_eq!(
        call(&address, json!({"op":"independent_work_page","offset":100}))?["items"]
            .as_array()
            .ok_or("missing independent page")?
            .len(),
        1
    );
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "q", "q"])?;
    Ok(())
}

#[test]
#[ignore = "requires tmux and loopback; run explicitly"]
fn priority_filter_selects_low_member_and_clears_without_mutation() -> TestResult<()> {
    let directory = std::env::temp_dir().join(format!("aviary-filter-tmux-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    drop(listener);
    std::fs::create_dir_all(&directory)?;
    let service = Command::new(env!("CARGO_BIN_EXE_aviary"))
        .arg("serve")
        .arg(directory.join("state.sqlite"))
        .arg(&address)
        .stderr(Stdio::null())
        .spawn()?;
    let fixture = Fixture {
        service,
        socket: directory.join("tmux.sock"),
        directory,
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(&address).is_err() {
        if Instant::now() >= deadline {
            return Err("service did not start".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut ids = Vec::new();
    for (agent, priority) in [("low-agent", 1), ("high-agent", 5)] {
        let result = call(
            &address,
            json!({"op":"submit","request":{"identity":format!("filter-{agent}"),
            "agent":agent,"question":"same question","options":[],"importance":priority}}),
        )?;
        ids.push(result["id"].as_i64().ok_or("missing id")?);
    }
    let before = call(&address, json!({"op":"decision_queue"}))?;
    tmux(
        &fixture.socket,
        &[
            "new-session",
            "-d",
            "-s",
            "aviary",
            "-x",
            "100",
            "-y",
            "30",
            env!("CARGO_BIN_EXE_aviary"),
            "tui",
            &address,
        ],
    )?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[1]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F"])?;
    wait_for(&fixture.socket, "Filter decisions:")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "1"])?;
    wait_for(&fixture.socket, "Decisions ≤1")?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[0]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "a"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[1]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "0"])?;
    wait_for(&fixture.socket, "Decisions ≤0")?;
    wait_for(&fixture.socket, "No decisions")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "a"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[1]))?;
    // Hold the disposable service while changing filters, so the earlier
    // refresh cannot complete before the newer unfiltered request is selected.
    assert!(Command::new("kill")
        .args(["-STOP", &fixture.service.id().to_string()])
        .status()?
        .success());
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "1"])?;
    wait_for(&fixture.socket, "Decisions ≤1")?;
    wait_for(&fixture.socket, "Loading...")?;
    thread::sleep(Duration::from_millis(100));
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F"])?;
    wait_for(&fixture.socket, "Filter decisions:")?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "a"])?;
    wait_for(&fixture.socket, "Aviary  Decisions | inbox")?;
    wait_for(&fixture.socket, "Loading...")?;
    assert!(Command::new("kill")
        .args(["-CONT", &fixture.service.id().to_string()])
        .status()?
        .success());
    wait_for(&fixture.socket, &format!("Decision #{}", ids[1]))?;
    assert_eq!(call(&address, json!({"op":"decision_queue"}))?, before);
    // A live effective-priority change can move a member out of, then back
    // into, the filtered view without answering it or moving its queue position.
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "1"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[0]))?;
    let changed = call(
        &address,
        json!({"op":"set_importance","id":ids[0],"importance":5}),
    )?;
    assert_eq!(changed["importance"], 5);
    wait_for(&fixture.socket, "No decisions")?;
    call(&address, json!({"op":"clear_importance","id":ids[0]}))?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[0]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "a"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[1]))?;
    let after = call(&address, json!({"op":"decision_queue"}))?;
    let stable_fields = |page: &Value| -> TestResult<Vec<(i64, i64, i64)>> {
        page["requests"]
            .as_array()
            .ok_or("missing queue")?
            .iter()
            .map(|item| {
                Ok((
                    item["id"].as_i64().ok_or("missing id")?,
                    item["importance"].as_i64().ok_or("missing priority")?,
                    item["position"].as_i64().ok_or("missing position")?,
                ))
            })
            .collect()
    };
    assert_eq!(stable_fields(&after)?, stable_fields(&before)?);
    for id in ids {
        assert!(call(&address, json!({"op":"get","id":id}))?["answer"].is_null());
    }
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "q"])?;
    Ok(())
}

#[test]
#[ignore = "requires tmux and loopback; run explicitly"]
fn priority_filter_wraps_across_pages_and_restores_full_queue() -> TestResult<()> {
    let directory =
        std::env::temp_dir().join(format!("aviary-filter-pages-tmux-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    drop(listener);
    std::fs::create_dir_all(&directory)?;
    let service = Command::new(env!("CARGO_BIN_EXE_aviary"))
        .arg("serve")
        .arg(directory.join("state.sqlite"))
        .arg(&address)
        .stderr(Stdio::null())
        .spawn()?;
    let fixture = Fixture {
        service,
        socket: directory.join("tmux.sock"),
        directory,
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(&address).is_err() {
        if Instant::now() >= deadline {
            return Err("service did not start".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut ids = Vec::new();
    for number in 0..4 {
        let result = call(
            &address,
            json!({"op":"submit","request":{
                "identity":format!("filtered-page-{number}"),"agent":"agent",
                "question":format!("Filter page {number}"),"context":"x".repeat(350_000),
                "options":[],"importance":if number == 0 { 5 } else { 1 }
            }}),
        )?;
        ids.push(result["id"].as_i64().ok_or("missing id")?);
    }
    let before = call(&address, json!({"op":"decision_queue"}))?;
    let first_page = call(
        &address,
        json!({"op":"filtered_grouped_decision_queue","max_importance":1}),
    )?;
    assert!(
        first_page["next_offset"].is_u64(),
        "filtered fixture must span pages"
    );
    tmux(
        &fixture.socket,
        &[
            "new-session",
            "-d",
            "-s",
            "aviary",
            "-x",
            "100",
            "-y",
            "30",
            env!("CARGO_BIN_EXE_aviary"),
            "tui",
            &address,
        ],
    )?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[0]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "1"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[1]))?;
    tmux(
        &fixture.socket,
        &["send-keys", "-t", "aviary:", "Tab", "Up"],
    )?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[3]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Down"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[1]))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "a"])?;
    wait_for(&fixture.socket, &format!("Decision #{}", ids[0]))?;
    assert_eq!(call(&address, json!({"op":"decision_queue"}))?, before);
    for id in ids {
        assert!(call(&address, json!({"op":"get","id":id}))?["answer"].is_null());
    }
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "q"])?;
    Ok(())
}

#[test]
#[ignore = "requires tmux and loopback; run explicitly"]
fn filtered_answer_draft_keeps_target_when_priority_changes() -> TestResult<()> {
    let directory =
        std::env::temp_dir().join(format!("aviary-filter-draft-tmux-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    drop(listener);
    std::fs::create_dir_all(&directory)?;
    let service = Command::new(env!("CARGO_BIN_EXE_aviary"))
        .arg("serve")
        .arg(directory.join("state.sqlite"))
        .arg(&address)
        .stderr(Stdio::null())
        .spawn()?;
    let fixture = Fixture {
        service,
        socket: directory.join("tmux.sock"),
        directory,
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(&address).is_err() {
        if Instant::now() >= deadline {
            return Err("service did not start".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let low = call(
        &address,
        json!({"op":"submit","request":{"identity":"filter-draft-low",
        "agent":"agent","question":"Draft original","options":[],"importance":1}}),
    )?["id"]
        .as_i64()
        .ok_or("missing id")?;
    let high = call(
        &address,
        json!({"op":"submit","request":{"identity":"filter-draft-high",
        "agent":"agent","question":"Other decision","options":[],"importance":5}}),
    )?["id"]
        .as_i64()
        .ok_or("missing id")?;
    tmux(
        &fixture.socket,
        &[
            "new-session",
            "-d",
            "-s",
            "aviary",
            "-x",
            "100",
            "-y",
            "30",
            env!("CARGO_BIN_EXE_aviary"),
            "tui",
            &address,
        ],
    )?;
    wait_for(&fixture.socket, &format!("Decision #{high}"))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "1"])?;
    wait_for(&fixture.socket, &format!("Decision #{low}"))?;
    tmux(
        &fixture.socket,
        &["send-keys", "-t", "aviary:", "j", "Enter", "draft text"],
    )?;
    wait_for(&fixture.socket, "draft text")?;
    call(
        &address,
        json!({"op":"set_importance","id":low,"importance":5}),
    )?;
    wait_for(
        &fixture.socket,
        "Request not on this queue page; draft retained",
    )?;
    wait_for(&fixture.socket, "draft text")?;
    assert!(call(&address, json!({"op":"get","id":low}))?["answer"].is_null());
    assert!(call(&address, json!({"op":"get","id":high}))?["answer"].is_null());
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "Enter"])?;
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let answer = call(&address, json!({"op":"get","id":low}))?["answer"].clone();
        if !answer.is_null() {
            assert_eq!(answer, json!({"type":"custom","value":"draft text"}));
            break;
        }
        if Instant::now() >= deadline {
            return Err("original answer was not submitted".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(call(&address, json!({"op":"get","id":high}))?["answer"].is_null());
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "q"])?;
    Ok(())
}
