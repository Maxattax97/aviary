#!/usr/bin/env python3
"""Inconsistent listener evidence must not be presented as observed."""
import ctypes
import json
import socket
import threading
from types import SimpleNamespace

from support import Service, Terminal
from zeromq_interop import Dealer, ZMQ_LINGER, ZMQ_RCVTIMEO


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "agent-a"]}})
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
                        if operation["op"] == "send_message":
                            assert operation.get("observe_listener") is True
                            calls.append(operation)
                        dealer.send(request["correlation"], operation, version=2)
                        response = dealer.receive(version=2)
                        if operation["op"] == "send_message":
                            response["result"]["listener_observation"] = "observed"
                            response["result"]["listener_observed_recipients"] = 2  # audience is one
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
                terminal.send("m")
                terminal.expect("Destination: all · group")
                terminal.send("\x14")
                terminal.expect("Choose recipient")
                terminal.send("agent-a\r")
                terminal.expect("Destination: all · agent-a")
                terminal.send("Legacy message\r")
                terminal.expect("Instruction sent · audience 1 · listener presence unknown")
                assert calls
                terminal.quit()
        finally:
            stopped.set()
            thread.join(5)
        assert not thread.is_alive() and not errors, errors
    print("Inconsistent listener count is displayed as unknown")


if __name__ == "__main__":
    main()
