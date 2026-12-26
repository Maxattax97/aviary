#!/usr/bin/env python3
"""Exercise provider-neutral inbox reservation, replay, and acknowledgment."""
import json
import sqlite3
import subprocess
from pathlib import Path

from support import BINARY, Service
from terminal_reconnect import restart, stop


def cli(service, *args, store=None):
    prefix = [str(BINARY), "agent-workflow", service.address, "agent"]
    return [*prefix, *(["--store", store] if store is not None else []), *args]


def call(service, *args, store=None):
    return json.loads(subprocess.check_output(cli(service, *args, store=store), timeout=10))


def send(service, identity, target):
    return service.call({"op": "send_message", "message": {
        "identity": identity, "channel": "all", "sender": "operator",
        "target": target, "body": identity,
    }})["id"]


def mark_handled(service, *ids):
    for ident in ids:
        service.call({"op": "set_message_state", "id": ident, "participant": "agent", "state": "handled"})


def expect_rejected(service, *args, store, error):
    result = subprocess.run(cli(service, *args, store=store), capture_output=True, text=True, timeout=10)
    assert result.returncode and not result.stdout and error in result.stderr, result


def main():
    with Service() as service:
        service.join_all("agent", "other")
        store = call(service, "store")["store"]
        call(service, "init", "--after", "0", store=store)
        direct = send(service, "direct", {"kind": "participant", "name": "agent"})
        send(service, "unrelated", {"kind": "participant", "name": "other"})
        group = send(service, "group", {"kind": "group"})

        commands = [subprocess.Popen(cli(service, "wait", store=store), stdout=subprocess.PIPE)
                    for _ in range(2)]
        try:
            batch, suppressed = sorted(
                (json.loads(child.communicate(timeout=8)[0]) for child in commands),
                key=lambda result: result["state"],
            )
        finally:
            for child in commands:
                if child.poll() is None:
                    child.kill()
                    child.wait()
        assert batch["state"] == "new" and suppressed["state"] == "pending"
        assert batch["batch"] == suppressed["batch"]
        assert [item["id"] for item in batch["items"]] == [direct, group]
        batch_id = str(batch["batch"])
        expect_rejected(service, "ack", batch_id, store=store, error="record handling")
        mark_handled(service, direct)
        expect_rejected(service, "ack", batch_id, store=store, error="record handling")

        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as database:
            # Schema 29 had the same inbox reservation representation.
            database.execute("DROP TABLE agent_workflow_tracks")
            database.execute("DROP INDEX agent_workflow_deferrals")
            database.execute("PRAGMA user_version=29")
        restart(service)
        assert call(service, "store")["store"] == store
        assert call(service, "pending", store=store) == dict(batch, state="replay")
        mark_handled(service, group)
        receipt = call(service, "ack", batch_id, store=store)
        assert receipt["through"] == group and call(service, "ack", batch_id, store=store) == receipt
        assert call(service, "status", store=store)["cursor"] == group
        assert call(service, "pending", store=store)["state"] == "idle"

        watcher = subprocess.Popen(cli(service, "wait", "--announce-presence", store=store), stdout=subprocess.PIPE)
        try:
            def listening():
                return service.call({"op": "listener_presence", "participant": "agent"})["presence"] == "observed"
            service.wait_for(listening, "participant presence")
            send(service, "unrelated while waiting", {"kind": "participant", "name": "other"})
            assert watcher.poll() is None
            stop(service)
            restart(service)
            service.wait_for(listening, "listener reconnect")
            fresh = send(service, "after reconnect", {"kind": "group"})
            arrived = json.loads(watcher.communicate(timeout=8)[0])
            assert arrived["state"] == "new" and [item["id"] for item in arrived["items"]] == [fresh]
            assert arrived["cursor"] == group
            assert call(service, "ack", batch_id, store=store) == receipt
            assert call(service, "pending", store=store)["batch"] == arrived["batch"]
        finally:
            if watcher.poll() is None:
                watcher.kill()
                watcher.wait()

        with Service() as other:
            assert call(other, "store")["store"] != store
            expect_rejected(other, "init", store=store, error="store changed")

    print("Native workflow verified direct/group batches, duplicate reservation suppression, handling receipts, replay, reconnect and store fencing")


if __name__ == "__main__":
    main()
