#!/usr/bin/env python3
"""Exercise native writes and recover committed receipts on disposable services."""

import ctypes
import json
from pathlib import Path
import socket
import sqlite3
import subprocess
import threading

from support import BINARY, Service
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer, MAX_FRAME, ZMQ_LINGER, ZMQ_RCVTIMEO, ZMQ_SNDTIMEO


def command(*args, stdin=None, success=True):
    result = subprocess.run(
        [str(BINARY), *map(str, args)], input=stdin, capture_output=True, timeout=20,
    )
    assert (result.returncode == 0) == success, (args, result.stdout, result.stderr)
    return json.loads(result.stdout) if result.stdout else None


def workflow(service, store, participant, kind):
    return service.call({
        "op": "agent_workflow", "store": store, "participant": participant,
        "action": {"kind": kind, **({"after": 0} if kind == "init" else {"offset": 0})},
    })


def key_count(service, identity):
    with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as db:
        return db.execute("SELECT count(*) FROM submission_keys WHERE identity = ?", (identity,)).fetchone()[0]


def writes(service):
    service.join_all("agent", "worker", "supervisor")
    folder = Path(service.directory.name)
    store = service.call({"op": "agent_workflow_store"})["store"]
    workflow(service, store, "agent", "init")
    workflow(service, store, "supervisor", "init")
    service.call({
        "op": "create_project", "id": "release", "description": "Release",
        "status": "in_progress", "priority": 3,
    })
    work = service.call({"op": "submit_work", "work": {"identity": "work", "body": "Review"}})["id"]
    content = "鳥 🪶 release\nDétails é\n"

    def write(verb, name, *args, participant="agent", stdin=None, success=True):
        prefix = [verb]
        if verb == "report":
            prefix.append(args[0])
            args = args[1:]
        return command(
            *prefix, service.address, participant, "--outbox", folder / name, *args,
            stdin=stdin, success=success,
        )

    plain = write("ask", "plain", "--store", store, "--question", "Free-form?")
    assert plain["tracking"] == "registered" and plain["acceptance"] == "accepted"
    project = write(
        "ask", "ask", "--store", store, "--track-as", "supervisor", "--project", "release",
        "--question-stdin", "--context", "Release work", "--explanation", "CI is green",
        "--action-detail", "cargo test --locked", "--activity", "release review",
        "--option", "Wait", "--option", "Proceed", "--recommend", 1,
        "--reason", "Ready", "--importance", 4, stdin=content.encode(),
    )
    assert project["id"] > plain["id"] and project["tracking"] == "registered"
    expected = {
        "identity": project["identity"], "agent": "agent", "question": content,
        "context": "Release work", "explanation": "CI is green", "activity": "release review",
        "action_detail": "cargo test --locked", "options": ["Wait", "Proceed"],
        "recommendation": 1, "reason": "Ready", "importance": 4,
    }
    retained = json.loads((folder / "ask").read_bytes())
    assert retained["operation"] == {"op": "submit_project_decision", "project_id": "release", "request": expected}
    assert retained["agent"] == {"participant": "agent", "store": store, "track_as": "supervisor"}
    assert (folder / "ask").stat().st_mode & 0o777 == 0o600
    assert (folder / "ask.receipt").stat().st_mode & 0o777 == 0o600
    assert service.call(retained["operation"])["id"] == project["id"]
    assert command("agent-write-resume", folder / "ask") == project
    checkpoint = folder / "ask.receipt"
    saved = checkpoint.read_bytes()
    stale = json.loads(saved)
    stale["retained"]["address"] = "127.0.0.1:1"
    checkpoint.write_text(json.dumps(stale))
    mismatch = command("agent-write-resume", folder / "ask", success=False)
    assert mismatch["acceptance"] == "unknown" and "does not match" in mismatch["error"]
    assert key_count(service, project["identity"]) == 1
    checkpoint.write_bytes(saved)
    assert command("agent-write-resume", folder / "ask", "--bridge")["tracking"] == "bridge"
    command("outbox-send", folder / "ask", success=False)

    request = write(
        "send", "direct", "--store", store, "--channel", "all", "--to", "worker",
        "--body-stdin", "--expect-reply", stdin=content.encode(),
    )
    assert request["tracking"] == "registered" and request["receipt"]["audience_size"] == 1
    inbox = service.call({"op": "inbox_page", "participant": "worker"})["messages"]
    assert [item["message"]["body"] for item in inbox if item["id"] == request["id"]] == [content]
    response = write("reply", "response", request["id"], "--body", content, participant="worker")
    assert response["receipt"]["request_id"] == request["id"]
    assert service.call({"op": "get_message_response", "id": request["id"]})["response"]["id"] == response["id"]
    group = write("send", "group", "--channel", "all", "--group", "--body", content)
    assert group["tracking"] == "not_requested" and group["receipt"]["audience_size"] > 1
    handled = write("reply", "handle", group["id"], "--handle", "--body-stdin", participant="worker", stdin=content.encode())
    assert handled["id"] == handled["receipt"]["reply_id"] and handled["receipt"]["id"] == group["id"]
    assert service.call({"op": "message_state", "id": group["id"], "participant": "worker"})["state"] == "handled"
    only = write("reply", "handle-only", group["id"], "--handle", participant="supervisor")
    assert only["id"] == group["id"] and only["receipt"]["reply_id"] is None

    tracks = workflow(service, store, "agent", "tracks")["tracks"]
    assert {(t["target"], t["id"]) for t in tracks} == {("decision", plain["id"]), ("reply", request["id"])}
    [delegated] = workflow(service, store, "supervisor", "tracks")["tracks"]
    assert (delegated["id"], delegated["requester"]) == (project["id"], "agent")

    reports = [
        ("status", ["agent", "--status-stdin"], {"agent": "agent", "status": content}, content.encode()),
        ("project", ["project", "release", "--owner", "agent", "--owner", "worker", "--update", content,
                     "--result", "Ready"], {"project_id": "release", "author": "agent", "result": "Ready",
                     "owners": ["agent", "worker"], "update": content}, None),
        ("shared", ["shared", work, "--owner", "agent", "--status", "blocked", "--update", content,
                    "--decision", project["id"]], {"work_id": work, "owners": ["agent"], "status": "blocked",
                    "update": content, "decision_id": project["id"]}, None),
        ("independent", ["independent", "test", "--description", "Review", "--update-stdin",
                        "--status", "in_progress"], {"work_key": "test", "description": "Review",
                        "status": "in_progress", "owners": None, "update": content}, content.encode()),
    ]
    for name, args, expected_fields, stdin in reports:
        result = write("report", name, *args, stdin=stdin)
        assert result["id"] > 0 and result["tracking"] == "not_requested"
        assert {key: result["receipt"][key] for key in expected_fields} == expected_fields
        assert command("agent-write-resume", folder / name) == result

    cases = [
        ("ask", ["--store", store, "--question", "x", "--option", "y", "--recommend", "1", "--reason", "x"], None),
        ("ask", ["--store", store, "--question", "x", "--option", "y", "--recommend", "0"], None),
        ("ask", ["--store", store, "--question", "x", "--question-stdin"], None),
        ("ask", ["--question", "x"], None),
        ("ask", ["--bridge", "--question", "x", "--importance", "6"], None),
        ("send", ["--channel", "all", "--group", "--to", "worker", "--body", "x"], None),
        ("send", ["--store", store, "--channel", "all", "--group", "--expect-reply", "--body", "x"], None),
        ("send", ["--channel", "all", "--group", "--body-stdin"], b"x" * (MAX_FRAME + 1)),
        ("send", ["--channel", "all", "--group", "--body-stdin"], b"\xff"),
        ("send", ["--channel", "all", "--group", "--body-stdin"], b'"' * (MAX_FRAME // 2)),
        ("reply", [0, "--body", "x"], None),
        ("reply", [request["id"]], None),
        ("report", ["agent", "--status-stdin"], b"x" * 4097),
        ("report", ["shared", work, "--owner", "agent", "--status", "completed", "--update", "x"], None),
        ("report", ["project", "release", "--owner", "agent", "--owner", "agent", "--update", "x"], None),
    ]
    for verb, args, stdin in cases:
        assert write(verb, "invalid", *args, stdin=stdin, success=False) is None
        assert not (folder / "invalid").exists()

    accepted = write("report", "limit", "agent", "--status-stdin", stdin=("鳥" * 1365 + "x").encode())
    assert len(accepted["receipt"]["status"].encode()) == 4096
    rejected = write("send", "rejected", "--channel", "missing", "--group", "--body", content, success=False)
    assert rejected["acceptance"] == "rejected" and "receipt" not in rejected
    assert key_count(service, rejected["identity"]) == 0
    assert json.loads((folder / "rejected").read_bytes())["operation"]["message"]["body"] == content

    conflict = write("send", "conflict", "--identity", group["identity"], "--channel", "all",
                     "--group", "--body", "Different content", success=False)
    assert conflict["acceptance"] == "rejected" and conflict["error"] == "identity conflict"
    assert key_count(service, group["identity"]) == 1
    fenced = write("ask", "wrong-store", "--identity", "fenced", "--store", "1" * 32,
                   "--question", "Wrong store?", success=False)
    assert fenced["acceptance"] == "unknown" and fenced["error"] == "agent workflow store changed"
    assert key_count(service, "fenced") == 0


class Proxy:
    """Intercept a predetermined sequence of test RPCs over the real transport."""

    def __init__(self, service, handlers):
        self.service = service
        self.handlers = handlers
        with socket.socket() as port:
            port.bind(("127.0.0.1", 0))
            self.address = f"127.0.0.1:{port.getsockname()[1]}"
        self.ready = threading.Event()
        self.errors = []
        self.thread = threading.Thread(target=self.run, daemon=True)

    def __enter__(self):
        self.thread.start()
        assert self.ready.wait(5) and not self.errors, self.errors
        return self

    def __exit__(self, *_):
        self.thread.join(15)
        assert not self.thread.is_alive() and not self.errors, self.errors

    def run(self):
        router = None
        dealer = None
        try:
            dealer = Dealer(self.service.address)
            lib = dealer.lib
            lib.zmq_bind.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
            router = lib.zmq_socket(dealer.context, 6)
            assert router
            for option, value in ((ZMQ_LINGER, 0), (ZMQ_RCVTIMEO, 12000), (ZMQ_SNDTIMEO, 5000)):
                number = ctypes.c_int(value)
                dealer.check(lib.zmq_setsockopt(router, option, ctypes.byref(number), ctypes.sizeof(number)))
            dealer.check(lib.zmq_bind(router, f"tcp://{self.address}".encode()))
            self.ready.set()

            def receive():
                buffer = ctypes.create_string_buffer(MAX_FRAME)
                size = dealer.check(lib.zmq_recv(router, buffer, len(buffer), 0))
                return buffer.raw[:size]

            def forward(operation):
                # Reconnect for each request so a service restart is real in this test.
                client = Dealer(self.service.address)
                try:
                    client.send("proxy", operation, version=2)
                    return client.receive(version=2)["result"]
                finally:
                    client.close()

            for handle in self.handlers:
                route = receive()
                request = json.loads(receive())
                result = handle(request["operation"], forward)
                if result is None:
                    continue
                payload = json.dumps(dict(version=2, correlation=request["correlation"], result=result)).encode()
                dealer.check(lib.zmq_send(router, ctypes.create_string_buffer(route), len(route), 2))
                dealer.check(lib.zmq_send(router, ctypes.create_string_buffer(payload), len(payload), 0))
        except Exception as error:
            self.errors.append(error)
            self.ready.set()
        finally:
            if router:
                dealer.lib.zmq_close(router)
            if dealer:
                dealer.close()


def recovery(service):
    service.join_all("agent", "worker")
    folder = Path(service.directory.name)
    store = service.call({"op": "agent_workflow_store"})["store"]
    workflow(service, store, "agent", "init")
    lost_path = folder / "lost"
    lost_ops = []

    def lost(operation, forward):
        assert operation["op"] == "send_message"
        lost_ops.append(operation)
        assert forward(operation)["id"] > 0
        # Drop the committed receipt to force a genuine transport timeout.

    def retry(operation, forward):
        assert operation == lost_ops[0]
        return forward(operation)

    with Proxy(service, [lost, retry]) as proxy:
        unknown = command("send", proxy.address, "agent", "--outbox", lost_path,
                          "--identity", "lost", "--channel", "all", "--to", "worker",
                          "--body", "One delivery", success=False)
        assert unknown["acceptance"] == "unknown" and unknown["error"] == "operation timed out"
        assert not (folder / "lost.receipt").exists()
        original = lost_path.read_bytes()
        recovered = command("agent-write-resume", lost_path)
        assert recovered["acceptance"] == "accepted" and lost_path.read_bytes() == original
        assert key_count(service, "lost") == 1

    crash_path = folder / "crash"
    tracking_started = threading.Event()

    def check_store(operation, forward):
        assert operation["op"] == "agent_workflow_store"
        return forward(operation)

    def submit(operation, forward):
        assert operation["op"] == "submit"
        return forward(operation)

    def pause_tracking(operation, _):
        assert operation["action"]["kind"] == "track"
        assert (folder / "crash.receipt").is_file()
        tracking_started.set()

    def finish_tracking(operation, forward):
        assert operation["op"] == "agent_workflow" and operation["action"]["kind"] == "track"
        return forward(operation)

    with Proxy(service, [check_store, submit, pause_tracking, finish_tracking]) as proxy:
        child = subprocess.Popen(
            [str(BINARY), "ask", proxy.address, "agent", "--outbox", str(crash_path),
             "--identity", "crash", "--store", store, "--question", "Proceed?"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        try:
            assert tracking_started.wait(8)
        finally:
            child.kill()
            assert child.communicate(timeout=5)[0] == b""
        accepted_id = json.loads((folder / "crash.receipt").read_bytes())["receipt"]["id"]
        stop(service)
        restart(service)
        completed = command("agent-write-resume", crash_path)
        assert completed["id"] == accepted_id and completed["tracking"] == "registered"
        assert key_count(service, "crash") == 1

    required_path = folder / "required"
    required = command("ask", service.address, "worker", "--outbox", required_path,
                       "--store", store, "--question", "Missing stream?", success=False)
    assert required["acceptance"] == "accepted" and required["tracking"] == "required"
    assert required["id"] > 0 and "not initialized" in required["error"]
    workflow(service, store, "worker", "init")
    recovered = command("agent-write-resume", required_path)
    assert recovered["id"] == required["id"] and recovered["tracking"] == "registered"

    service.join_all("delegate")
    reply_path = folder / "reply-required"
    waiting = command("send", service.address, "delegate", "--outbox", reply_path,
                      "--store", store, "--identity", "reply-required", "--channel", "all",
                      "--to", "worker", "--body", "Please reply", "--expect-reply", success=False)
    assert waiting["acceptance"] == "accepted" and waiting["tracking"] == "required"
    reply_id = command("reply", service.address, "worker", "--outbox", folder / "early-reply",
                       waiting["id"], "--body", "Ready")["id"]
    stop(service)
    restart(service)
    workflow(service, store, "delegate", "init")
    tracked = command("agent-write-resume", reply_path)
    assert tracked["id"] == waiting["id"] and tracked["tracking"] == "registered"
    assert service.call({"op": "get_message_response", "id": waiting["id"]})["response"]["id"] == reply_id
    assert key_count(service, "reply-required") == 1

    with Proxy(service, [submit]) as proxy:
        bridge_path = folder / "bridge"
        handoff = command("ask", proxy.address, "agent", "--outbox", bridge_path,
                          "--bridge", "--question", "Use legacy wait?")
        assert handoff["acceptance"] == "accepted" and handoff["tracking"] == "bridge"
        assert command("agent-write-resume", bridge_path) == handoff
    assert all(track["id"] != handoff["id"] for track in workflow(service, store, "agent", "tracks")["tracks"])


def main():
    with Service() as service:
        writes(service)
    with Service() as service:
        recovery(service)
    print("Native writes, legacy handoff, lost receipts and restart-safe tracking verified")


if __name__ == "__main__":
    main()
