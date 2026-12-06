//! Explicit compatibility check with a separately supplied old service.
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
#[ignore = "requires tmux, loopback and a pre-filter service binary"]
fn priority_filter_does_not_show_unfiltered_data_from_old_service() -> TestResult<()> {
    let old_binary = std::env::var_os("AVIARY_TEST_OLD_SERVICE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_BIN_EXE_aviary"))
                .parent()
                .expect("binary directory")
                .join("aviary-pre-filter-service")
        });
    if !old_binary.is_file() {
        return Err(format!(
            "supply a pre-filter service at {} or set AVIARY_TEST_OLD_SERVICE",
            old_binary.display()
        )
        .into());
    }
    let directory =
        std::env::temp_dir().join(format!("aviary-old-filter-tmux-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    drop(listener);
    std::fs::create_dir_all(&directory)?;
    let service = Command::new(old_binary)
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
            return Err("old service did not start".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let id = call(
        &address,
        json!({"op":"submit","request":{"identity":"old-filter-high",
        "agent":"agent","question":"high priority original","options":[],"importance":5}}),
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
    wait_for(&fixture.socket, &format!("Decision #{id}"))?;
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "1"])?;
    wait_for(&fixture.socket, "Decisions ≤1")?;
    wait_for(&fixture.socket, "Refresh incomplete: decisions")?;
    let screen = tmux(&fixture.socket, &["capture-pane", "-p", "-t", "aviary:"])?;
    assert!(
        !screen.contains(&format!("Decision #{id}")),
        "unfiltered decision remained visible: {screen}"
    );
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "F", "a"])?;
    wait_for(&fixture.socket, &format!("Decision #{id}"))?;
    assert!(call(&address, json!({"op":"get","id":id}))?["answer"].is_null());
    tmux(&fixture.socket, &["send-keys", "-t", "aviary:", "q"])?;
    Ok(())
}
