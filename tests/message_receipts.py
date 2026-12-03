#!/usr/bin/env python3
"""Verify bounded recipient state and audience snapshots across restart."""
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        members = ["operator"] + [f"agent-{i:03}" for i in range(105)]
        service.call({"op": "create_channel", "channel": {"name": "all", "members": members}})
        def send(identity, target):
            return service.call({"op": "send_message", "message": {"identity": identity, "channel": "all", "sender": "operator", "target": target, "body": "receipt fixture"}})
        group_response = send("receipts-group", {"kind": "group"})
        direct_response = send("receipts-direct", {"kind": "participant", "name": "agent-104"})
        group, direct = group_response["id"], direct_response["id"]
        assert group_response["audience_size"] == 105 and group_response["listener_presence"] == "unknown"
        assert direct_response["audience_size"] == 1 and direct_response["listener_presence"] == "unknown"
        service.call({"op": "set_message_state", "id": group, "participant": "agent-000", "state": "read"})
        service.call({"op": "set_message_state", "id": group, "participant": "agent-104", "state": "handled"})
        def page(message, offset=0):
            return service.call({"op": "message_receipts_page", "id": message, "offset": offset})
        first = page(group)
        assert first["id"] == group and first["audience_size"] == 105
        assert len(first["recipients"]) == 100 and first["next_offset"] == 100
        assert first["recipients"][0] == {"participant": "agent-000", "state": "read"}
        assert first["recipients"][1] == {"participant": "agent-001", "state": "unacknowledged"}
        second = page(group, 100)
        assert second["audience_size"] == 105 and second["next_offset"] is None
        assert second["recipients"][-1] == {"participant": "agent-104", "state": "handled"}
        assert page(direct)["audience_size"] == 1
        assert page(direct)["recipients"] == [{"participant": "agent-104", "state": "unacknowledged"}]
        assert page(group, 999)["recipients"] == []
        assert service.run({"op": "message_receipts_page", "id": 999999}).returncode != 0
        stop(service)
        restart(service)
        assert page(group) == first and page(group, 100) == second
        assert send("receipts-group", {"kind": "group"}) == group_response
        assert send("receipts-direct", {"kind": "participant", "name": "agent-104"}) == direct_response
    print("Recipient receipts, bounded pages and audience snapshots survived restart")


if __name__ == "__main__":
    main()
