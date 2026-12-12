#!/usr/bin/env python3
"""Display connection-scoped listener evidence on a named send."""
import json
import subprocess
from support import BINARY, Service, Terminal


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "a", "b"]}})
        waiter = subprocess.Popen([str(BINARY), "wait-inbox", service.address, "a", "--announce-presence"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            service.wait_for(lambda: service.call({"op": "listener_presence", "participant": "a"})["presence"] == "observed", "listener connected")
            with Terminal(service) as terminal:
                terminal.expect("No decisions")
                terminal.send("m")
                terminal.expect("Destination: all · group")
                terminal.send("\x14")
                terminal.expect("Choose recipient")
                terminal.send("a\r")
                terminal.expect("Destination: all · a")
                terminal.send("Work\r")
                terminal.expect("Instruction sent · audience 1 · listener connection observed")
                stdout, stderr = waiter.communicate(timeout=5)
                assert waiter.returncode == 0, stderr
                assert json.loads(stdout)["message"]["body"] == "Work"
                terminal.send("m")
                terminal.expect("Destination: all · group")
                terminal.send("\x14")
                terminal.expect("Choose recipient")
                terminal.send("b\r")
                terminal.expect("Destination: all · b")
                terminal.send("Other\r")
                terminal.expect("Instruction sent · audience 1 · listener presence unknown")
                terminal.quit()
        finally:
            if waiter.poll() is None:
                waiter.kill()
                waiter.wait()
    print("Named send displays observed connection and unknown without evidence")


if __name__ == "__main__":
    main()
