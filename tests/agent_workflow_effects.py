#!/usr/bin/env python3
"""Exercise the native dispatch guard and durable effect reconciliation."""
from concurrent.futures import ThreadPoolExecutor

from agent_workflow_inbox import call, expect_rejected, mark_handled, send
from agent_workflow_tracks import decision, reply, request_reply, reserve
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.join_all("agent", "worker")
        store = call(service, "store")["store"]
        call(service, "init", store=store)

        def cli(*args):
            return call(service, *args, store=store)

        def grant(name, *, canceled=False):
            ident = str(decision(service, name, "agent"))
            cli("track", "decision", ident)
            if canceled:
                cli("cancel", "decision", ident, "--reason", "Scope changed before answer")
            service.call({"op": "answer_custom", "id": int(ident), "value": "Proceed with the approved scope"})
            wake = cli("wait")
            return ident, wake

        def start(batch, kind, ident, effect):
            return cli("start-effect", str(batch["batch"]), kind, ident, "--effect", effect)

        early, canceled_wake = grant("early stop", canceled=True)
        assert canceled_wake["cancellations"] == [
            {"target": "decision", "id": int(early), "reason": "Scope changed before answer"},
        ]
        assert start(canceled_wake, "decision", early, "early-stop")["state"] == "canceled"
        cli("ack", str(canceled_wake["batch"]))

        late, wake = grant("late stop")
        stop_id = send(service, "Stop the previously approved action", {"kind": "group"})
        assert start(wake, "decision", late, "late-stop")["state"] == "inbox_pending"
        assert [item["id"] for item in cli("drain")["items"]] == [stop_id]
        reason = f"Operator stop in message {stop_id}"
        receipt = cli("cancel", "decision", late, "--reason", reason)
        assert cli("cancel", "decision", late, "--reason", reason) == receipt
        mark_handled(service, stop_id)
        assert cli("drain")["items"] == []
        stop(service)
        restart(service)
        replay = cli("pending")
        assert replay["items"] == wake["items"] and replay["cancellations"][0]["reason"] == reason
        assert start(wake, "decision", late, "late-stop")["state"] == "canceled"
        cli("ack", str(wake["batch"]))
        assert reserve(service, store)["state"] == "idle"

        uncertain, wake = grant("single admission")
        with ThreadPoolExecutor(max_workers=2) as pool:
            states = sorted(pool.map(
                lambda _: start(wake, "decision", uncertain, "dispatch-1")["state"], range(2)
            ))
        assert states == ["started", "uncertain"], states
        stop(service)
        restart(service)
        assert start(wake, "decision", uncertain, "dispatch-1")["state"] == "uncertain"
        expect_rejected(service, "start-effect", str(wake["batch"]), "decision", uncertain,
                        "--effect", "different-id", store=store, error="identity conflict")
        expect_rejected(service, "ack", str(wake["batch"]), store=store, error="reconcile")
        cli("cancel", "decision", uncertain, "--reason", "Stop after unknown dispatch")
        state = start(wake, "decision", uncertain, "dispatch-1")
        assert state["state"] == "uncertain" and state["cancellation"]
        finish = ("finish-effect", "decision", uncertain, "--effect", "dispatch-1",
                  "--disposition", "held", "--detail", "Verified recipient did not start work")
        held = cli(*finish)
        assert held["state"] == "held" and cli(*finish) == held
        cli("ack", str(wake["batch"]))
        assert start(wake, "decision", uncertain, "dispatch-1")["state"] == "held"

        original = request_reply(service, "reply to handle", "agent")
        cli("track", "reply", str(original))
        response = reply(service, original)
        wake = cli("wait")
        assert wake["items"][0]["inbox_id"] == response
        assert start(wake, "reply", str(original), "apply-reply")["state"] == "started"
        cli("finish-effect", "reply", str(original), "--effect", "apply-reply",
            "--disposition", "completed", "--detail", "Recorded the correlated result")
        expect_rejected(service, "ack", str(wake["batch"]), store=store, error="record handling")
        mark_handled(service, response)
        cli("ack", str(wake["batch"]))
        assert reserve(service, store)["state"] == "idle"

        # A whole-batch review admits an addressed message effect. A later
        # unhandled arrival must be reviewed, even if delivered over a group.
        first = send(service, "first inbox action", {"kind": "group"})
        second = send(service, "another action", {"kind": "participant", "name": "agent"})
        wake = cli("wait")
        assert [item["id"] for item in wake["items"]] == [first, second]
        later = send(service, "queue an independent action", {"kind": "group"})
        assert start(wake, "message", str(first), "message-effect")["state"] == "inbox_pending"
        page = cli("drain")
        assert page["through"] == later and not page["more"]
        assert cli("drain", "--after", str(later))["items"] == []
        newest = send(service, "new instruction after review", {"kind": "group"})
        cmd = ("start-effect", str(wake["batch"]), "message", str(first),
               "--effect", "message-effect", "--reviewed-through")
        assert cli(*cmd, str(later))["state"] == "inbox_pending"
        newer = cli("drain", "--after", str(later))
        assert newer["through"] == newest and [item["id"] for item in newer["items"]] == [newest]
        assert cli(*cmd, str(newest))["state"] == "started"
        assert cli("effect-status", "message", str(first))["state"] == "uncertain"
        cli("finish-effect", "message", str(first), "--effect", "message-effect",
            "--disposition", "completed", "--detail", "Verified existing result")
        mark_handled(service, first, second)
        cli("ack", str(wake["batch"]))
        deferred = cli("wait")
        assert [item["id"] for item in deferred["items"]] == [later, newest]
        mark_handled(service, later, newest)
        cli("ack", str(deferred["batch"]))

        original = request_reply(service, "late registration after inbox handling", "agent")
        response = reply(service, original)
        wake = cli("wait")
        assert wake["items"][0]["kind"] == "message"
        mark_handled(service, response)
        cli("ack", str(wake["batch"]))
        cli("track", "reply", str(original))
        wake = cli("wait")
        assert wake["items"][0]["kind"] == "reply"
        assert start(wake, "reply", str(original), "duplicate-reply")["state"] == "handled"
        cli("ack", str(wake["batch"]))
        assert reserve(service, store)["state"] == "idle"

    print("Native workflow verified cancellation precedence, inbox drain, a single effect admission, restart and receipt replay")


if __name__ == "__main__":
    main()
