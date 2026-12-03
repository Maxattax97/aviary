#!/usr/bin/env python3
"""Exercise recipient waits and retained cursor recovery on loopback."""
import json
import subprocess
import time

from support import BINARY, Service
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b", "c"]}})

        def send(identity, target):
            return service.call({"op": "send_message", "message": {"identity": identity,
                "channel": "team", "sender": "a", "target": target, "body": identity}})["id"]

        def wait(after):
            return subprocess.Popen([str(BINARY), "wait-inbox", service.address, "b", "--after", str(after)],
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

        waiter = wait(0)
        try:
            time.sleep(0.4)
            send("other", {"kind": "participant", "name": "c"})
            time.sleep(0.3)
            assert waiter.poll() is None
            direct = send("direct", {"kind": "participant", "name": "b"})
            output, error = waiter.communicate(timeout=5)
            assert waiter.returncode == 0, error
            assert json.loads(output)["id"] == direct
        finally:
            if waiter.poll() is None:
                waiter.kill()
                waiter.wait()

        group = send("group", {"kind": "group"})
        last = send("last", {"kind": "participant", "name": "b"})
        live = wait(last)
        time.sleep(0.4)
        live_group = send("live-group", {"kind": "group"})
        output, error = live.communicate(timeout=5)
        assert live.returncode == 0, error
        assert json.loads(output)["id"] == live_group

        disconnected = wait(live_group)
        time.sleep(0.4)
        stop(service)
        _, error = disconnected.communicate(timeout=8)
        assert disconnected.returncode != 0, error
        restart(service)
        offline = send("after-restart", {"kind": "participant", "name": "b"})
        for cursor, expected in [(direct, group), (group, last), (direct, group)]:
            result = wait(cursor)
            output, error = result.communicate(timeout=5)
            assert result.returncode == 0, error
            assert json.loads(output)["id"] == expected
        result = wait(live_group)
        output, error = result.communicate(timeout=5)
        assert result.returncode == 0, error
        assert json.loads(output)["id"] == offline
        assert service.call({"op": "inbox_next", "participant": "c", "after": 0})["message"]["message"]["identity"] == "other"
        old_client = Dealer(service.address)
        try:
            old_client.send("legacy", {"op": "inbox", "participant": "b"}, version=1)
            legacy = old_client.receive(version=1)["result"]["messages"]
            assert [item["id"] for item in legacy] == [direct, group, last, live_group, offline]
        finally:
            old_client.close()
    print("Recipient wait, group routing, cursor replay and service restart passed")


if __name__ == "__main__":
    main()
