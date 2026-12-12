#!/usr/bin/env python3
"""A mismatched grant receipt retains the original retry identity."""
import ctypes
import json
import socket
import threading
from types import SimpleNamespace

from support import Service, Terminal
from zeromq_interop import Dealer, ZMQ_LINGER, ZMQ_RCVTIMEO


def main():
    with Service() as service:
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
                    elif operation["op"] == "grant_standing_approval":
                        calls.append(operation)
                        dealer.send(request["correlation"], operation, version=2)
                        response = dealer.receive(version=2)
                        if len(calls) == 1:
                            response["result"]["outcome"] = "wrong"
                    else:
                        dealer.send(request["correlation"], operation, version=2)
                        response = dealer.receive(version=2)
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
                terminal.send("v")
                terminal.expect("P Standing approvals")
                terminal.send("P")
                terminal.expect("No approvals on this page")
                terminal.send("g")
                terminal.expect("Participant (exact label)")
                terminal.send("worker\r")
                terminal.expect("Action class (exact label)")
                terminal.send("push\r")
                terminal.expect("Report-back instruction")
                terminal.send("report\r")
                screen = terminal.expect("Review standing approval")
                for _ in range(20):
                    if b"Enter grants" in screen: break
                    terminal.send("\r")
                    screen = terminal.expect("Review standing approval")
                else: raise AssertionError("review did not reach final page")
                terminal.send("\r")
                terminal.expect("Enter retries unchanged", timeout=12)
                assert len(calls) == 1
                terminal.send("X")  # Editing is locked while outcome is uncertain.
                terminal.send("\r")
                terminal.expect("Standing approval recorded", timeout=12)
                assert len(calls) == 2 and calls[0] == calls[1]
                assert service.call({"op":"check_standing_approval", "participant":"worker", "action_class":"push"})["outcome"] == "standing_approval"
                terminal.send("q")
                terminal.expect("P Standing approvals")
                terminal.send("q")
                terminal.expect("No decisions")
                terminal.quit()
        finally:
            stopped.set()
            thread.join(5)
        assert not thread.is_alive() and not errors, errors
    print("Mismatched grant receipt remains unknown and retries the identical action")


if __name__ == "__main__":
    main()
