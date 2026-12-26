#!/usr/bin/env python3
"""Exercise provider-neutral inbox reservation, replay, and acknowledgment."""
import json
import select
import sqlite3
import subprocess
from pathlib import Path

from support import BINARY, Service
from terminal_reconnect import listening as endpoint_listening, restart, stop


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
        expect_rejected(service, "init", "--after", "1", store=store, error="invalid request")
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
            database.execute("DROP TABLE agent_workflow_effects")
            database.execute("DROP TABLE agent_workflow_cancellations")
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
            assert not select.select([watcher.stdout], [], [], 0.25)[0]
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

        mark_handled(service, fresh)
        call(service, "ack", str(arrived["batch"]), store=store)
        backlog = [send(service, f"bounded item {i}", {"kind": "group"}) for i in range(27)]
        page = call(service, "drain", store=store)
        assert page["more"] and page["through"] == backlog[24]
        assert [item["id"] for item in page["items"]] == backlog[:25]
        tail = call(service, "drain", "--after", str(page["through"]), store=store)
        assert not tail["more"] and [item["id"] for item in tail["items"]] == backlog[25:]
        for expected in (backlog[:25], backlog[25:]):
            portion = call(service, "wait", store=store)
            assert [item["id"] for item in portion["items"]] == expected
            mark_handled(service, *expected)
            call(service, "ack", str(portion["batch"]), store=store)
        assert call(service, "status", store=store)["cursor"] == backlog[-1]

        # Reusing the exact same endpoint does not make another store safe.
        stop(service)
        empty = Path(service.directory.name) / "different.sqlite"
        service.process = subprocess.Popen([str(BINARY), "serve", str(empty), service.address],
                                           stderr=subprocess.DEVNULL)
        host, port = service.address.rsplit(":", 1)
        service.wait_for(lambda: endpoint_listening(host, int(port)), "different store at same address")
        assert call(service, "store")["store"] != store
        expect_rejected(service, "init", store=store, error="store changed")
        stop(service)
        restart(service)
        assert call(service, "status", store=store)["cursor"] == backlog[-1]

    print("Native workflow verified direct/group batches, duplicate reservation suppression, handling receipts, replay, reconnect and store fencing")


if __name__ == "__main__":
    main()
