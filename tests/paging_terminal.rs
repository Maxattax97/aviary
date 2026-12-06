//! Explicit tmux integration check for multi-page queue wrapping.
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
