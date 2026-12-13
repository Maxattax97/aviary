#!/usr/bin/env python3
"""Exercise page-shift selection and action targets through the live terminal."""
import json
import subprocess

from support import BINARY, Service, Terminal


def submit_large(service, operation):
    result = subprocess.run(
        [str(BINARY), "call", service.address, "-"], input=json.dumps(operation),
        text=True, capture_output=True, timeout=15, check=True,
    )
    return json.loads(result.stdout)["id"]


def main():
    large = "x" * 400_000
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "selection-team", "members": ["operator", "agent"]}})
        decisions, notices, messages = [], [], []
        for number in range(4):
            decisions.append(submit_large(service, {"op": "submit", "request": {
                "identity": f"selection-decision-{number}", "agent": "agent",
                "question": f"Selection decision {number}", "context": large,
                "options": [], "importance": 1}}))
            notices.append(submit_large(service, {"op": "submit_notice", "notice": {
                "identity": f"selection-notice-{number}", "agent": "agent",
                "work": f"Selection notice {number}", "result": large, "priority": 1}}))
            messages.append(submit_large(service, {"op": "send_message", "message": {
                "identity": f"selection-message-{number}", "channel": "selection-team",
                "sender": "agent", "target": {"kind": "participant", "name": "operator"},
                "body": f"Selection message {number} " + large}}))

        decision_page = service.call({"op": "grouped_decision_queue", "offset": 0, "include_seen": True})
        notice_page = service.call({"op": "notices_page", "offset": 0, "include_seen": True})
        inbox_page = service.call({"op": "pending_inbox_page", "participant": "operator", "offset": 0, "include_seen": True})
        # This fixture needs at least one item on each side of each boundary.
        d_boundary, n_boundary, m_boundary = (page["next_offset"] for page in (decision_page, notice_page, inbox_page))
        assert all(isinstance(n, int) and 1 < n < 4 for n in (d_boundary, n_boundary, m_boundary))
        with Terminal(service, columns=100, rows=30) as terminal:
            terminal.expect(f"Decision #{decisions[0]}")
            for index in range(1, d_boundary):
                terminal.send("l")
                terminal.expect(f"Decision #{decisions[index]}")
            target = decisions[d_boundary - 1]
            submit_large(service, {"op": "submit", "request": {
                "identity": "selection-decision-priority", "agent": "agent",
                "question": "Higher priority decision", "context": large,
                "options": [], "importance": 5}})
            # The next original is absent from the old page and appears beside
            # the recovered selection after the new decision shifts it forward.
            terminal.expect(f"Selection decision {d_boundary}", timeout=20)
            terminal.expect(f"Decision #{target}")
            terminal.send("p4")
            terminal.expect("Action accepted")
            page = service.call({"op": "decision_queue", "offset": 0})
            while not any(item["id"] == target for item in page["requests"]):
                assert page["next_offset"] is not None
                page = service.call({"op": "decision_queue", "offset": page["next_offset"]})
            assert next(item for item in page["requests"] if item["id"] == target)["importance"] == 4

            terminal.send("n")
            terminal.expect(f"Notice #{notices[0]}")
            for index in range(1, n_boundary):
                terminal.send("l")
                terminal.expect(f"Notice #{notices[index]}")
            target = notices[n_boundary - 1]
            submit_large(service, {"op": "submit_notice", "notice": {
                "identity": "selection-notice-priority", "agent": "agent",
                "work": "Higher priority notice", "result": large, "priority": 5}})
            terminal.expect(f"Selection notice {n_boundary}", timeout=20)
            terminal.expect(f"Notice #{target}")
            terminal.send("d")
            terminal.expect("Notice dismissed")
            state = service.call({"op": "notices_page", "include_dismissed": True, "offset": 0})
            while not any(item["id"] == target for item in state["notices"]):
                assert state["next_offset"] is not None
                state = service.call({"op": "notices_page", "include_dismissed": True, "offset": state["next_offset"]})
            assert next(item for item in state["notices"] if item["id"] == target)["dismissed"]

            terminal.send("i")
            terminal.expect(f"Message #{messages[0]}")
            terminal.send("U")
            terminal.expect("unhandled")
            for index in range(1, m_boundary + 1):
                terminal.send("l")
                terminal.expect(f"Message #{messages[index]}")
            target = messages[m_boundary]
            service.call({"op": "set_message_state", "id": messages[0], "participant": "operator", "state": "handled"})
            # The preceding message is absent from the old page and appears on
            # the recovered earlier page after the first message is handled.
            terminal.expect(f"#{messages[m_boundary - 1]}", timeout=20)
            terminal.expect(f"Message #{target}")
            terminal.send("D")
            terminal.expect("Message recorded as handled")
            assert service.call({"op": "message_state", "id": target, "participant": "operator"})["state"] == "handled"
            unrelated = messages[-1] if messages[-1] != target else messages[1]
            assert service.call({"op": "message_state", "id": unrelated, "participant": "operator"})["state"] == "unread"
            terminal.send("q")
            terminal.quit()
    print("Live page-shift recovery kept decision, notice and inbox action targets")


if __name__ == "__main__":
    main()
