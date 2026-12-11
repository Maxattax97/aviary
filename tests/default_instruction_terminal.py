#!/usr/bin/env python3
"""Exercise the default instruction identity and provisioning contract."""

from support import Service, Terminal


def inbox(service, participant):
    return service.call({"op": "inbox", "participant": participant})["messages"]


def valid_channel():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {
            "name": "all", "members": ["operator", "a", "b"]
        }})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            for text in ("First default instruction", "Second default instruction"):
                before_a, before_b = inbox(service, "a"), inbox(service, "b")
                terminal.send("m")
                terminal.expect("Destination: all · group")
                terminal.send(text)
                terminal.expect(text)
                assert inbox(service, "a") == before_a
                assert inbox(service, "b") == before_b
                terminal.send("\r")
                terminal.expect("Instruction sent · audience 2")
            terminal.quit()

        a, b = inbox(service, "a"), inbox(service, "b")
        assert [item["message"]["body"] for item in a] == [
            "First default instruction", "Second default instruction"
        ]
        assert a == b
        first, second = (item["message"] for item in a)
        assert first["identity"] and second["identity"]
        assert first["identity"] != second["identity"]
        assert all(message["channel"] == "all" and message["sender"] == "operator"
                   and message["target"] == {"kind": "group"} for message in (first, second))
        retry = service.call({"op": "send_message", "message": first})
        assert retry["id"] == a[0]["id"]
        assert inbox(service, "a") == a and inbox(service, "b") == b
        conflict = dict(first, body="Conflicting use of identity")
        assert service.run({"op": "send_message", "message": conflict}).returncode != 0
        assert inbox(service, "a") == a and inbox(service, "b") == b


def unsuitable_channel(members):
    with Service() as service:
        if members is not None:
            service.call({"op": "create_channel", "channel": {"name": "all", "members": members}})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Destination: all · group")
            terminal.send("Retain this draft")
            terminal.expect("Retain this draft")
            terminal.send("\r")
            terminal.expect("Rejected:")
            terminal.expect("Retain this draft")
            assert not inbox(service, "a")
            terminal.send("\x1b")
            terminal.expect("Discard this")
            terminal.send("y")
            terminal.expect("No decisions")
            terminal.quit()


def main():
    valid_channel()
    for members in (None, ["operator"], ["a"]):
        unsuitable_channel(members)
    print("Default identities, confirmation, retry, conflicts and unsuitable channels passed")


if __name__ == "__main__":
    main()
