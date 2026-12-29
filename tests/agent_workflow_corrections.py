#!/usr/bin/env python3
"""Exercise the upgraded workflow with a disposable store and a simulated host."""
import json
import os
import select
import sqlite3
import subprocess
from pathlib import Path

from agent_workflow_inbox import call, cli, expect_rejected, mark_handled, send
from agent_workflow_tracks import decision, reply, request_reply
from support import BINARY, Service
from terminal_reconnect import restart, stop


def correct(service, ident, key):
    return service.call({"op": "submit_correction", "identity": key,
                         "decision_id": ident, "text": "Hold " + key})["id"]


def confirm(service, item):
    operation = {"op": "acknowledge_correction", "id": item["id"],
                 "participant": item["recipient"], "identity": f'ack-{item["id"]}'}
    assert service.call(operation) == service.call(operation)


def wait(service, store):
    result = call(service, "wait", "--corrections", store=store)
    assert result["state"] == "new", result
    return result


def ack(service, store, batch):
    receipt = call(service, "ack", str(batch["batch"]), store=store)
    assert receipt["through"] == batch["through"]


def fair():
    with Service() as service:
        service.join_all("agent", "worker", "delegate")
        store = call(service, "store")["store"]
        call(service, "init", store=store)
        d = decision(service, "choice", "delegate")
        call(service, "track", "decision", str(d), store=store)
        service.call({"op": "answer_custom", "id": d, "value": "Go"})
        request = request_reply(service, "ask", "delegate")
        reply(service, request)
        call(service, "track", "reply", str(request), store=store)
        target = {"kind": "participant", "name": "agent"}
        for index, kind in enumerate(["message", "decision_answered", "reply", "correction"]):
            # Keep the inbox continuously nonempty, including across a restart.
            send(service, f"busy-{index}", target)
            batch = wait(service, store)
            [item] = batch["items"]
            assert item["kind"] == kind, item
            if index == 0:
                mark_handled(service, item["id"])
            if index == 1:
                correction = correct(service, d, "late")
                result = call(service, "start-effect", str(batch["batch"]), "decision", str(d),
                              "--effect", "publish", store=store)
                assert result["state"] == "corrected" and result["correction_id"] == correction
            if index == 2:
                assert item["request_id"] == request
                stop(service)
                restart(service)
            if index == 3:
                assert item["recipient"] == "delegate" and item["id"] == correction
                expect_rejected(service, "ack", str(batch["batch"]), store=store,
                                error="acknowledge each correction")
                args = ("ack-correction", str(batch["batch"]), str(correction))
                receipt = call(service, *args, store=store)
                assert receipt["id"] == correction and receipt["acknowledged_at"]
                assert call(service, *args, store=store) == receipt
                stop(service)
                restart(service)
                assert call(service, "pending", "--corrections", store=store)["items"] == [item]
            ack(service, store, batch)
        batch = wait(service, store)
        assert [it["message"]["identity"] for it in batch["items"]] == ["busy-1", "busy-2", "busy-3"]
        mark_handled(service, *(it["id"] for it in batch["items"]))
        ack(service, store, batch)
        # A later correction must wake the subscriber after terminal track acknowledgment.
        listener = subprocess.Popen(cli(service, "wait", "--corrections", "--announce-presence",
                                        store=store), stdout=subprocess.PIPE, text=True)
        try:
            followup = correct(service, d, "after-terminal")
            stdout, _ = listener.communicate(timeout=8)
            assert listener.returncode == 0
            batch = json.loads(stdout)
            [item] = batch["items"]
            assert item["id"] == followup
            confirm(service, item)
            ack(service, store, batch)
        finally:
            if listener.poll() is None:
                listener.kill()
                listener.wait()


def migrate():
    # Optionally use the actual prior executable for both halves of the compatibility check.
    baseline = os.environ.get("AVIARY_V31_BINARY")
    with Service(Path(baseline) if baseline else BINARY) as service:
        service.join_all("agent", "delegate")
        store = call(service, "store")["store"]
        call(service, "init", store=store)
        if baseline:
            expect_rejected(service, "wait", "--corrections", store=store, error="lacks correction-aware")
        first = send(service, "before-upgrade", {"kind": "participant", "name": "agent"})
        pending = call(service, "wait", store=store)
        stop(service)
        with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as database:
            if not baseline:
                database.execute("DROP TABLE agent_workflow_v2")
                database.execute("PRAGMA user_version=31")
            assert database.execute("PRAGMA user_version").fetchone()[0] == 31
        restart(service)
        assert call(service, "wait", "--corrections", store=store)["state"] == "pending"
        replay = call(service, "pending", "--corrections", store=store)
        assert replay["items"] == pending["items"] and replay["batch"] == pending["batch"]
        expect_rejected(service, "wait", store=store, error="requires --corrections")
        expect_rejected(service, "pending", store=store, error="requires --corrections")
        expect_rejected(service, "disable-corrections", store=store, error="pending batch")
        mark_handled(service, first)
        ack(service, store, replay)
        delegated = decision(service, "while-offline", "delegate")
        own = decision(service, "own", "agent")
        for ident in (delegated, own):
            service.call({"op": "answer_custom", "id": ident, "value": "Answered offline"})
        older = correct(service, delegated, "older")
        newer = correct(service, own, "newer")
        batch = wait(service, store)
        [item] = batch["items"]
        assert item["id"] == newer
        confirm(service, item)
        ack(service, store, batch)
        call(service, "track", "decision", str(delegated), store=store)
        events = []
        for _ in range(2):
            batch = wait(service, store)
            [item] = batch["items"]
            events.append(item["kind"])
            if item["kind"] == "correction":
                assert item["id"] == older
                confirm(service, item)
            else:
                assert item["decision_id"] == delegated
                assert call(service, "start-effect", str(batch["batch"]), "decision",
                            str(delegated), "--effect", "late", store=store)["state"] == "corrected"
            ack(service, store, batch)
        assert sorted(events) == ["correction", "decision_answered"]
        assert call(service, "disable-corrections", store=store)["cursor"] == first
        second = send(service, "after-rollback", {"kind": "participant", "name": "agent"})
        legacy = cli(service, "wait", store=store)
        if baseline:
            legacy[0] = baseline
        assert json.loads(subprocess.check_output(legacy, timeout=8))["items"][0]["id"] == second


def missed_wake():
    with Service() as service:
        store = call(service, "store")["store"]
        call(service, "init", store=store)
        d = decision(service, "no-inbox", "delegate")
        service.call({"op": "answer_custom", "id": d, "value": "While away"})
        stop(service)
        restart(service)
        listener = subprocess.Popen(cli(service, "wait", "--corrections", "--announce-presence",
                                        store=store), stdout=subprocess.PIPE, text=True)
        try:
            def listening():
                return service.call({"op": "listener_presence", "participant": "agent"})["presence"] == "observed"
            service.wait_for(listening, "simulated supervisor")
            assert not select.select([listener.stdout], [], [], 0.25)[0]
            call(service, "track", "decision", str(d), store=store)
            # Lose the host wake after reservation, before the agent receives it.
            assert listener.wait(timeout=8) == 0
            stop(service)
            restart(service)
            pending = call(service, "wait", "--corrections", store=store)
            assert pending["state"] == "pending"
            replay = call(service, "pending", "--corrections", store=store)
            assert replay["batch"] == pending["batch"] and replay["through"] == 0
            [item] = replay["items"]
            assert item["kind"] == "decision_answered" and item["decision_id"] == d
            assert item["answer"]["value"] == "While away"
            ack(service, store, replay)
            assert service.call({"op": "agent_workflow", "store": store, "participant": "agent",
                                 "action": {"kind": "reserve_v2"}})["state"] == "idle"
        finally:
            if listener.poll() is None:
                listener.kill()
                listener.wait()


if __name__ == "__main__":
    missed_wake()
    fair()
    migrate()
    print("Fair delivery, correction fence, crash replay, late registration and migration passed")
