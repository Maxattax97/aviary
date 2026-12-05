#!/usr/bin/env python3
"""Exercise an agent-owned processed cursor across local process restarts."""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from support import BINARY, Service
from terminal_reconnect import restart, stop


def save(state_path, state):
    temporary = state_path.with_suffix(".tmp")
    with temporary.open("w") as stream:
        json.dump(state, stream)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, state_path)
    directory = os.open(state_path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(directory)
    finally:
        os.close(directory)


def agent(address, state_path, count, crash_before_save):
    state = json.loads(state_path.read_text()) if state_path.exists() else {"after": 0, "processed": []}
    for _ in range(count):
        result = subprocess.run([str(BINARY), "wait-inbox", address, "agent-b", "--after", str(state["after"])],
                                capture_output=True, text=True, timeout=10, check=True)
        item = json.loads(result.stdout)
        print(json.dumps({"id": item["id"], "body": item["message"]["body"]}), flush=True)
        if crash_before_save:
            os._exit(42)
        state["processed"].append(item["message"]["body"])
        state["after"] = item["id"]
        save(state_path, state)


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "--agent":
        agent(sys.argv[2], Path(sys.argv[3]), int(sys.argv[4]), sys.argv[5] == "crash")
        return
    with Service() as service, tempfile.TemporaryDirectory(prefix="aviary-agent-state-") as directory:
        state_path = Path(directory) / "state.json"
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["agent-a", "agent-b", "agent-c"]}})

        def send(identity, target):
            return service.call({"op": "send_message", "message": {"identity": identity,
                "channel": "team", "sender": "agent-a", "target": target, "body": identity}})["id"]

        def start(count, crash=False):
            return subprocess.Popen([sys.executable, __file__, "--agent", service.address,
                                     str(state_path), str(count), "crash" if crash else "save"],
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

        first_agent = start(1)
        first = send("first", {"kind": "participant", "name": "agent-b"})
        output, error = first_agent.communicate(timeout=15)
        assert first_agent.returncode == 0, error
        assert json.loads(output) == {"id": first, "body": "first"}
        assert json.loads(state_path.read_text()) == {"after": first, "processed": ["first"]}

        # No agent-b process is running while these messages are accepted.
        send("unrelated", {"kind": "participant", "name": "agent-c"})
        group = send("offline-group", {"kind": "group"})
        direct = send("offline-direct", {"kind": "participant", "name": "agent-b"})
        stop(service)
        restart(service)
        resumed = start(2)
        output, error = resumed.communicate(timeout=15)
        assert resumed.returncode == 0, error
        assert [json.loads(line) for line in output.splitlines()] == [
            {"id": group, "body": "offline-group"}, {"id": direct, "body": "offline-direct"}]
        assert json.loads(state_path.read_text()) == {
            "after": direct, "processed": ["first", "offline-group", "offline-direct"]}

        replay_id = send("replay-after-crash", {"kind": "participant", "name": "agent-b"})
        interrupted = start(1, crash=True)
        output, error = interrupted.communicate(timeout=15)
        assert interrupted.returncode == 42, error
        assert json.loads(output) == {"id": replay_id, "body": "replay-after-crash"}
        assert json.loads(state_path.read_text())["after"] == direct
        resumed = start(1)
        output, error = resumed.communicate(timeout=15)
        assert resumed.returncode == 0, error
        assert json.loads(output) == {"id": replay_id, "body": "replay-after-crash"}
        assert json.loads(state_path.read_text())["processed"] == [
            "first", "offline-group", "offline-direct", "replay-after-crash"]
    print("Agent cursor survived restart, offline delivery and replay before saved progress")


if __name__ == "__main__":
    main()
