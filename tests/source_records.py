#!/usr/bin/env python3
"""Browse exact source records without substring or case leakage."""
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["alpha", "alpha-extra", "beta"]}})
        expected = set()
        for n in range(27):
            ident = service.call({"op": "submit", "request": {"identity": f"source-exact-{n}", "agent": "alpha", "question": f"Decision {n}", "options": []}})["id"]
            expected.add(("decision", ident))
        service.call({"op": "submit", "request": {"identity": "other-decision", "agent": "alpha-extra", "question": "alpha occurs here", "options": []}})
        message = service.call({"op": "send_message", "message": {"identity": "source-exact-message", "channel": "team", "sender": "alpha", "target": {"kind": "participant", "name": "beta"}, "body": "Message"}})["id"]
        expected.add(("message", message))
        notice = service.call({"op": "submit_notice", "notice": {"identity": "source-exact-notice", "agent": "alpha", "work": "Work", "result": "Done"}})["id"]
        expected.add(("notice", notice))
        unusual = "alpha\0tail"
        unusual_id = service.call({"op": "submit", "request": {"identity": "source-nul", "agent": unusual, "question": "Embedded NUL", "options": []}})["id"]
        unusual_page = service.call({"op": "source_records_page", "source": unusual})
        assert [(item["id"], item["sender"]) for item in unusual_page["items"]] == [(unusual_id, unusual)]
        query = {"op": "source_records_page", "source": "alpha"}
        first = service.call(query)
        assert first["source"] == "alpha" and len(first["items"]) == 25 and first["next_after"] is not None
        second = service.call(dict(query, after=first["next_after"]))
        items = first["items"] + second["items"]
        assert second["next_after"] is None and {(item["kind"], item["id"]) for item in items} == expected
        assert all(item["sender"] == "alpha" for item in items)
        assert service.call({"op": "source_records_page", "source": "ALPHA"})["items"] == []
        assert service.run({"op": "source_records_page", "source": "", "after": None}).returncode != 0
        stop(service)
        restart(service)
        assert service.call(query) == first
    print("Exact source records preserve kind, cursor, case and restart behavior")


if __name__ == "__main__":
    main()
