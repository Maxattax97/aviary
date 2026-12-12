#!/usr/bin/env python3
"""Report races and unconfirmed seen receipts in the history UI."""
import ctypes
import json
import socket
import threading
from types import SimpleNamespace
from support import Service, Terminal
from zeromq_interop import Dealer, ZMQ_LINGER, ZMQ_RCVTIMEO


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "seen-race", "agent": "a", "question": "Race decision", "options": []}})["id"]
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            address = f"127.0.0.1:{sock.getsockname()[1]}"
        ready, stopped = threading.Event(), threading.Event()
        errors, marks = [], []
        def proxy():
            dealer = Dealer(service.address)
            lib = dealer.lib
            lib.zmq_bind.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
            router = lib.zmq_socket(dealer.context, 6)
            try:
                for option, value in [(ZMQ_LINGER, 0), (ZMQ_RCVTIMEO, 100)]:
                    number = ctypes.c_int(value)
                    dealer.check(lib.zmq_setsockopt(router, option, ctypes.byref(number), ctypes.sizeof(number)))
                dealer.check(lib.zmq_bind(router, f"tcp://{address}".encode()))
                ready.set()
                while not stopped.is_set():
                    route = ctypes.create_string_buffer(256)
                    size = lib.zmq_recv(router, route, len(route), 0)
                    if size < 0:
                        continue
                    payload = ctypes.create_string_buffer(1_048_577)
                    length = dealer.check(lib.zmq_recv(router, payload, len(payload), 0))
                    request = json.loads(payload.raw[:length])
                    operation = request["operation"]
                    if operation["op"] == "subscribe_changes":
                        response = {"version": 2, "correlation": request["correlation"], "result": {"watching": True}}
                    else:
                        if operation["op"] == "mark_operator_seen":
                            marks.append(operation)
                            if len(marks) == 1:
                                service.call({"op": "set_importance", "id": decision, "importance": 3})
                        dealer.send(request["correlation"], operation, version=2)
                        response = dealer.receive(version=2)
                        if operation["op"] == "mark_operator_seen" and len(marks) == 2:
                            response["result"]["state"] = "invalid"
                    raw = json.dumps(response).encode()
                    dealer.check(lib.zmq_send(router, route, size, 2))
                    dealer.check(lib.zmq_send(router, raw, len(raw), 0))
            except BaseException as error:
                errors.append(error)
                ready.set()
            finally:
                lib.zmq_close(router)
                dealer.close()
        thread = threading.Thread(target=proxy, daemon=True)
        thread.start()
        assert ready.wait(5) and not errors, errors
        try:
            with Terminal(SimpleNamespace(address=address)) as terminal:
                terminal.expect("Race decision")
                terminal.send("H")
                terminal.expect("History | decisions")
                terminal.send("V")
                terminal.expect("Race decision")
                terminal.send("S")
                terminal.expect("Seen state: record changed; inspect the latest version")
                state = service.call({"op": "operator_seen_state", "kind": "decision", "id": decision})
                assert state["state"] == "changed" and state["seen_revision"] == marks[0]["revision"]
                terminal.expect("Race decision")
                terminal.send("S")
                terminal.expect("Seen state unconfirmed:")
                assert len(marks) == 2 and marks[1]["revision"] > marks[0]["revision"]
                terminal.send("q")
                terminal.expect("Race decision")
                terminal.quit()
        finally:
            stopped.set()
            thread.join(5)
        assert not thread.is_alive() and not errors, errors
    print("Seen race and malformed receipt are visible in history")


if __name__ == "__main__":
    main()
