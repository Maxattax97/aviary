#!/usr/bin/env python3
"""Drop a correction reply and verify the terminal retries the same identity."""
import ctypes
import json
import socket
import threading
from types import SimpleNamespace

from support import Service, Terminal
from zeromq_interop import Dealer, ZMQ_LINGER, ZMQ_RCVTIMEO


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "lost-correction-ui",
                                "agent": "agent-a", "question": "Proceed?", "options": ["yes"]}})["id"]
        service.call({"op": "answer", "id": decision, "index": 0})
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            address = f"127.0.0.1:{sock.getsockname()[1]}"
        ready, stopped, dropped = threading.Event(), threading.Event(), threading.Event()
        calls, errors = [], []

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
                        dealer.send(request["correlation"], operation, version=2)
                        response = dealer.receive(version=2)
                        if operation["op"] == "submit_correction":
                            calls.append(operation)
                            if not dropped.is_set():
                                dropped.set()
                                continue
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
                terminal.expect("No decisions")
                terminal.send(f"gd{decision}\r")
                terminal.expect("History | decisions")
                terminal.send("C")
                terminal.expect("Correct answer (no rollback)")
                terminal.send("Use the revised plan\r")
                assert dropped.wait(5)
                terminal.expect("Unconfirmed:", timeout=16)
                assert len(calls) == 1
                assert len(service.call({"op": "decision_corrections_page", "decision_id": decision})["corrections"]) == 1
                terminal.send("x")  # an uncertain draft is locked
                terminal.send("\r")
                terminal.expect("History | corrections")
                terminal.expect("Use the revised plan")
                assert len(calls) == 2 and calls[0] == calls[1]
                assert len(service.call({"op": "decision_corrections_page", "decision_id": decision})["corrections"]) == 1
                terminal.send("q")
                terminal.expect("No decisions")
                terminal.quit()
        finally:
            stopped.set()
            thread.join(5)
        assert not thread.is_alive() and not errors, errors
    print("Lost correction reply remains unconfirmed and identical retry is singular")


if __name__ == "__main__":
    main()
