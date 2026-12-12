#!/usr/bin/env python3
"""Discovery optionally reports participant-labeled listener evidence."""
import json
import subprocess
from support import ROOT, Service
from zeromq_interop import Dealer
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "review-team", "members": ["a", "b"]}})
        for kind, name in (("participant", "a"), ("participant", "b"), ("group", "review-team")):
            service.call({"op": "publish_capabilities", "identity": f"cap-{name}", "kind": kind, "name": name, "capabilities": ["review"]})
        def discover(observe=True):
            return service.call({"op": "discover_capabilities", "capability": "review", "observe_listener": observe})["matches"]
        legacy = discover(False)
        assert all("listener_observation" not in item and item["availability"] == "unknown" for item in legacy)
        listener = Dealer(service.address)
        try:
            listener.send("named", {"op": "subscribe_inbox_changes", "participant": "a"}, version=2)
            assert listener.receive(version=2)["result"]["watching"]
            items = {(item["kind"], item["name"]): item for item in discover()}
            assert items[("participant", "a")]["listener_observation"] == "observed"
            assert items[("participant", "b")]["listener_observation"] == "unknown"
            assert items[("group", "review-team")]["listener_observation"] == "unknown"
            assert all(item["availability"] == "unknown" for item in items.values())
            example = subprocess.run(["python3", str(ROOT / "examples/delegation_agent.py"), service.address, "discover", "review", "--observe-listener"], text=True, capture_output=True, timeout=10)
            assert example.returncode == 0, example.stderr
            assert any(item["name"] == "a" and item["listener_observation"] == "observed" for item in json.loads(example.stdout)["matches"])
        finally:
            listener.close()
        service.wait_for(lambda: all(item["listener_observation"] == "unknown" for item in discover()), "listener disconnect")
        stop(service)
        restart(service)
        assert all(item["listener_observation"] == "unknown" for item in discover())
    print("Capability listener observations remain distinct from availability")


if __name__ == "__main__":
    main()
