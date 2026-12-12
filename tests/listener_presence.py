#!/usr/bin/env python3
"""Participant-scoped listener evidence is connection-scoped and optional."""
import json
import subprocess
from support import BINARY, Service
from zeromq_interop import Dealer
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b", "c"]}})
        def presence(name):
            result = service.call({"op": "listener_presence", "participant": name})
            assert result["participant"] == name
            return result["presence"]
        assert presence("b") == "unknown" and presence("c") == "unknown"
        waiter = subprocess.Popen([str(BINARY), "wait-inbox", service.address, "b", "--announce-presence"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            service.wait_for(lambda: presence("b") == "observed", "named listener observation")
            assert presence("c") == "unknown"
            other = service.call({"op": "send_message", "observe_listener": True, "message": {"identity": "presence-other", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "c"}, "body": "Other"}})
            assert other["listener_observation"] == "unknown"
            operation = {"op": "send_message", "observe_listener": True, "message": {"identity": "presence-message", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "Work"}}
            message = service.call(operation)
            assert message["listener_presence"] == "unknown" and message["listener_observation"] == "observed"
            stdout, stderr = waiter.communicate(timeout=10)
            assert waiter.returncode == 0, stderr
            assert json.loads(stdout)["id"] == message["id"]
            service.wait_for(lambda: presence("b") == "unknown", "listener disconnect")
            assert service.call(operation)["listener_observation"] == "unknown"
            assert presence("c") == "unknown"
            generic = service.call({"op": "send_message", "message": {"identity": "legacy-presence", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "c"}, "body": "Legacy"}})
            assert "listener_observation" not in generic
            listener = Dealer(service.address)
            try:
                listener.send("named", {"op": "subscribe_inbox_changes", "participant": "c"}, version=2)
                assert listener.receive(version=2)["result"]["watching"] is True
                group = service.call({"op": "send_message", "observe_listener": True, "message": {"identity": "presence-group", "channel": "team", "sender": "a", "target": {"kind": "group"}, "body": "Group"}})
                assert group["listener_observation"] == "observed" and group["listener_observed_recipients"] == 1
            finally:
                listener.close()
        finally:
            if waiter.poll() is None:
                waiter.kill()
                waiter.wait()
        first, second = Dealer(service.address), Dealer(service.address)
        try:
            first.send("first", {"op": "subscribe_inbox_changes", "participant": "b"}, version=2)
            second.send("second", {"op": "subscribe_inbox_changes", "participant": "b"}, version=2)
            assert first.receive(version=2)["result"]["watching"] is True
            assert second.receive(version=2)["result"]["watching"] is True
            assert presence("b") == "observed"
            first.close()
            assert presence("b") == "observed"
            second.close()
            service.wait_for(lambda: presence("b") == "unknown", "all named listeners disconnect")
        finally:
            first.close()
            second.close()
        generic = Dealer(service.address)
        try:
            generic.send("generic", {"op": "subscribe_changes"}, version=2)
            assert generic.receive(version=2)["result"]["watching"] is True
            assert presence("b") == "unknown"
        finally:
            generic.close()
        assert service.run({"op": "listener_presence", "participant": " "}).returncode != 0
        listener = Dealer(service.address)
        try:
            listener.send("restart", {"op": "subscribe_inbox_changes", "participant": "b"}, version=2)
            assert listener.receive(version=2)["result"]["watching"] is True
            assert presence("b") == "observed"
            stop(service)
            restart(service)
            assert presence("b") == "unknown"
        finally:
            listener.close()
    print("Explicit listener observation appears and clears with its connection")


if __name__ == "__main__":
    main()
