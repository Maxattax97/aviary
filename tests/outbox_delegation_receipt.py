#!/usr/bin/env python3
"""A delegation response receipt with the wrong request remains unknown."""
import ctypes
import json
import socket
import threading
from pathlib import Path
from support import Service
from outbox import command
from zeromq_interop import Dealer


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        request_id = service.call({"op": "delegate_work", "delegation": {"identity": "original-delegation", "channel": "team", "sender": "a", "recipient": "b", "work_key": "issue-42", "capability": "review", "task": "Review"}})["id"]
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            address = f"127.0.0.1:{sock.getsockname()[1]}"
        ready = threading.Event()
        errors = []

        def proxy():
            dealer = None
            router = None
            try:
                dealer = Dealer(service.address)
                lib = dealer.lib
                lib.zmq_bind.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
                router = lib.zmq_socket(dealer.context, 6)  # ROUTER
                if not router:
                    raise RuntimeError("cannot create router")
                for option, value in ((17, 0), (27, 10000), (28, 10000)):
                    number = ctypes.c_int(value)
                    dealer.check(lib.zmq_setsockopt(router, option, ctypes.byref(number), ctypes.sizeof(number)))
                dealer.check(lib.zmq_bind(router, f"tcp://{address}".encode()))
                ready.set()
                for attempt in range(2):
                    buf = ctypes.create_string_buffer(1_048_577)
                    n = dealer.check(lib.zmq_recv(router, buf, len(buf), 0))
                    route = buf.raw[:n]
                    n = dealer.check(lib.zmq_recv(router, buf, len(buf), 0))
                    request = json.loads(buf.raw[:n])
                    dealer.send(request["correlation"], request["operation"], version=2)
                    response = dealer.receive(version=2)
                    if attempt == 0:
                        response["result"]["request_id"] = request_id + 1  # service really committed
                    payload = json.dumps(response).encode()
                    route_buf = ctypes.create_string_buffer(route)
                    payload_buf = ctypes.create_string_buffer(payload)
                    dealer.check(lib.zmq_send(router, route_buf, len(route), 2))
                    dealer.check(lib.zmq_send(router, payload_buf, len(payload), 0))
            except Exception as exc:
                errors.append(exc)
                ready.set()
            finally:
                if router:
                    dealer.lib.zmq_close(router)
                if dealer:
                    dealer.close()

        thread = threading.Thread(target=proxy)
        thread.start()
        assert ready.wait(5) and not errors
        path = Path(service.directory.name) / "receipt.json"
        operation = {"op": "respond_delegation", "response": {"identity": "receipt-retry", "request_id": request_id, "sender": "b", "work_key": "issue-42", "status": "completed", "result": "One delivery"}}
        assert command("outbox-stage", path, address, json.dumps(operation)).returncode == 0
        first = command("outbox-send", path)
        assert first.returncode != 0 and "acceptance unknown" in first.stderr and not first.stdout
        assert path.exists()
        second = command("outbox-send", path)
        assert second.returncode == 0, second.stderr
        receipt = json.loads(second.stdout)
        assert receipt["state"] == "accepted" and receipt["receipt"]["id"] > 0
        thread.join(10)
        assert not thread.is_alive() and not errors, errors
        messages = service.call({"op": "inbox_page", "participant": "a"})["messages"]
        assert len(messages) == 1 and messages[0]["id"] == receipt["receipt"]["id"]
    print("Mismatched delegation receipt stays unknown; retry recovers one response")


if __name__ == "__main__":
    main()
