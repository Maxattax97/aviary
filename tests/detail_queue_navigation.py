#!/usr/bin/env python3
"""Exercise detail-focused queue wrapping across service pages."""
import json
import subprocess

from support import BINARY, Service, Terminal


def main():
    with Service() as service:
        def submit_large(operation):
            result = subprocess.run([str(BINARY), "call", service.address, "-"], input=json.dumps(operation), text=True, capture_output=True, timeout=15, check=True)
            return json.loads(result.stdout)
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent"]}})
        decisions, notices, messages = [], [], []
        for i in range(3):
            decisions.append(submit_large({"op": "submit", "request": {"identity": f"detail-nav-d{i}", "agent": "agent", "question": f"Decision {i}", "context": "x" * 400_000, "options": []}})["id"])
            notices.append(submit_large({"op": "submit_notice", "notice": {"identity": f"detail-nav-n{i}", "agent": "agent", "work": f"Notice {i}", "result": "x" * 400_000}})["id"])
            messages.append(submit_large({"op": "send_message", "message": {"identity": f"detail-nav-m{i}", "channel": "all", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": f"Message {i} " + "x" * 400_000}})["id"])
        assert service.call({"op": "grouped_decision_queue", "offset": 0})["next_offset"] is not None
        assert service.call({"op": "notices_page", "offset": 0})["next_offset"] is not None
        assert service.call({"op": "inbox_page", "participant": "operator", "offset": 0})["next_offset"] is not None
        with Terminal(service) as terminal:
            terminal.expect(f"Decision #{decisions[0]}")
            terminal.send("h")
            terminal.expect(f"Decision #{decisions[2]}", timeout=20)
            terminal.send("l")
            terminal.expect(f"Decision #{decisions[0]}", timeout=20)
            terminal.send("i")
            terminal.expect(f"Message #{messages[0]}", timeout=20)
            terminal.send("h")
            terminal.expect(f"Message #{messages[2]}", timeout=20)
            terminal.send("l")
            terminal.expect(f"Message #{messages[0]}", timeout=20)
            terminal.send("n")
            terminal.expect(f"Notice #{notices[0]}", timeout=20)
            terminal.send("h")
            terminal.expect(f"Notice #{notices[2]}", timeout=20)
            terminal.send("l")
            terminal.expect(f"Notice #{notices[0]}", timeout=20)
            terminal.send("n")
            terminal.expect(f"Decision #{decisions[0]}", timeout=20)
            terminal.quit()
        assert all(service.call({"op": "get", "id": item})["answer"] is None for item in decisions)
        found = []
        offset = 0
        while offset is not None:
            page = service.call({"op": "notices_page", "offset": offset})
            found.extend(item["id"] for item in page["notices"])
            offset = page["next_offset"]
        assert found == notices
    print("Detail navigation wrapped across decision, inbox and notice pages without submission")


if __name__ == "__main__":
    main()
