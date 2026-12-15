#!/usr/bin/env python3
"""Exercise default group startup, enrollment, and a real predecessor database."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from support import Service
from terminal_reconnect import restart, stop


def channel(name, *members):
    return {"op": "create_channel", "channel": {"name": name, "members": members}}


def group(identity, sender="operator"):
    return {"op": "send_message", "message": {
        "identity": identity, "channel": "all", "sender": sender,
        "target": {"kind": "group"}, "body": identity,
    }}


def audience(service, receipt):
    page = service.call({"op": "message_receipts_page", "id": receipt["id"]})
    return {item["participant"] for item in page["recipients"]}


def inbox(service, participant):
    return service.call({"op": "inbox", "participant": participant})["messages"]


def new_database():
    with Service() as service:
        # The operator can use all immediately. An empty fan-out still fails.
        direct = group("operator-self")
        direct["message"]["target"] = {"kind": "participant", "name": "operator"}
        assert audience(service, service.call(direct)) == {"operator"}
        assert service.run(group("empty-group")).returncode != 0
        assert service.run({"op": "join_all", "participant": ""}).returncode != 0
        assert service.run(channel("all", "operator", "unjoined")).returncode != 0

        service.join_all("first")
        before = group("before-join")
        receipt = service.call(before)
        assert audience(service, receipt) == {"first"}
        with ThreadPoolExecutor(max_workers=4) as pool:
            list(pool.map(service.join_all, ["second", "third", "second", "first"]))

        stop(service)
        restart(service)
        assert service.call(before) == receipt
        assert not inbox(service, "second")
        later = service.call(group("after-join", sender="first"))
        assert audience(service, later) == {"operator", "second", "third"}
        assert inbox(service, "second")[0]["id"] == later["id"]
        assert not inbox(service, "unjoined")


def existing_database(predecessor, existing_all):
    with Service(predecessor) as service:
        team = channel("team", "unrelated", "legacy")
        service.call(team)
        if existing_all:
            service.call(channel("all", "legacy", "peer"))
            message = group("legacy-message", sender="legacy")
            receipt = service.call(message)
            assert audience(service, receipt) == {"peer"}

        stop(service)
        restart(service)
        service.join_all("new-agent")
        assert service.call(team)["channel"]["members"] == ["legacy", "unrelated"]
        assert service.run(channel("team", "legacy", "new-agent")).returncode != 0
        if existing_all:
            assert service.call(message) == receipt
            assert audience(service, receipt) == {"peer"}
            assert not inbox(service, "new-agent")
        later = service.call(group("after-upgrade"))
        assert audience(service, later) == (
            {"legacy", "peer", "new-agent"} if existing_all else {"new-agent"}
        )
        assert not inbox(service, "unrelated")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("predecessor", type=lambda path: Path(path).resolve())
    args = parser.parse_args()
    new_database()
    existing_database(args.predecessor, existing_all=False)
    existing_database(args.predecessor, existing_all=True)
    print("Clean startup and both predecessor cases passed, with durable enrollment and stable audiences")


if __name__ == "__main__":
    main()
