#!/usr/bin/env python3
"""Exercise explicit group and named operator message routing."""
import json
import subprocess

from support import BINARY, Service, Terminal


def main():
    with Service() as service:
        service.join_all("a", "b")
        setup = {"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "b"]}}
        created = service.call(setup)
        assert service.call(setup) == created
        conflict = service.run({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "c"]}})
        assert conflict.returncode != 0
        assert service.call(setup) == created
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Destination: all · group")
            terminal.send("group message\r")
            terminal.expect("Instruction sent · audience 2 · listener presence unknown")
            first = service.call({"op": "inbox", "participant": "a"})["messages"][0]["id"]
            waiter = subprocess.Popen([str(BINARY), "wait-inbox", service.address, "a", "--after", str(first)],
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

            terminal.send("m")
            terminal.expect("Destination: all · group")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send("a\r")
            terminal.expect("Destination: all · a")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send("b\x1b")
            terminal.expect("Destination: all · a")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send("\x04")
            terminal.expect("Destination: all · group")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send("a\r")
            terminal.expect("Destination: all · a")
            terminal.send("direct message")
            assert len(service.call({"op": "inbox", "participant": "a"})["messages"]) == 1
            terminal.send("\r")
            terminal.expect("Instruction sent · audience 1 · listener presence unknown")
            output, error = waiter.communicate(timeout=5)
            assert waiter.returncode == 0, error
            assert json.loads(output)["message"]["body"] == "direct message"

            terminal.send("m")
            terminal.expect("Destination: all · group")
            terminal.send("\x14")
            terminal.expect("Choose recipient")
            terminal.send("missing\r")
            terminal.expect("Destination: all · missing")
            terminal.send("must not fan out\r")
            terminal.expect("Rejected:")
            terminal.expect("Destination: all · missing")
            terminal.send("\x1b")
            terminal.expect("Discard this")
            terminal.send("y")
            terminal.expect("No decisions")
            terminal.quit()

        a = service.call({"op": "inbox", "participant": "a"})["messages"]
        b = service.call({"op": "inbox", "participant": "b"})["messages"]
        assert [item["message"]["body"] for item in a] == ["group message", "direct message"]
        assert [item["message"]["body"] for item in b] == ["group message"]
        assert service.call({"op": "inbox", "participant": "c"})["messages"] == []
        assert a[1]["message"]["target"] == {"kind": "participant", "name": "a"}
    print("Default group, selected recipient and invalid recipient routing passed")


if __name__ == "__main__":
    main()
