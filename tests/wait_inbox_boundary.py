#!/usr/bin/env python3
"""Control the subscription boundary and count idle waiter reads."""
import ctypes
import json
import socket
import subprocess
import threading
import time

from support import BINARY, Service
from zeromq_interop import Dealer, ZMQ_LINGER, ZMQ_RCVTIMEO


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        with socket.socket() as port:
            port.bind(("127.0.0.1", 0))
            address = f"127.0.0.1:{port.getsockname()[1]}"
        ready, stopped, initial_read, release = (threading.Event() for _ in range(4))
        reads, errors = [], []

        def proxy():
            dealer = Dealer(service.address)
            lib = dealer.lib
            lib.zmq_bind.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
            router = lib.zmq_socket(dealer.context, 6)
            pending = None
            try:
                for option, value in [(ZMQ_LINGER, 0), (ZMQ_RCVTIMEO, 50)]:
                    number = ctypes.c_int(value)
                    dealer.check(lib.zmq_setsockopt(router, option, ctypes.byref(number), ctypes.sizeof(number)))
                dealer.check(lib.zmq_bind(router, f"tcp://{address}".encode()))
                ready.set()
                while not stopped.is_set():
                    if pending is not None and release.is_set():
                        route, correlation = pending
                        raw = json.dumps({"version": 2, "correlation": correlation, "result": {"watching": True}}).encode()
                        dealer.check(lib.zmq_send(router, route, len(route), 2))
                        dealer.check(lib.zmq_send(router, raw, len(raw), 0))
                        pending = None
                    route_buffer = ctypes.create_string_buffer(256)
                    size = lib.zmq_recv(router, route_buffer, len(route_buffer), 0)
                    if size < 0:
                        continue
                    route = route_buffer.raw[:size]
                    payload = ctypes.create_string_buffer(1_048_577)
                    length = dealer.check(lib.zmq_recv(router, payload, len(payload), 0))
                    request = json.loads(payload.raw[:length])
                    operation = request["operation"]
                    if operation["op"] == "subscribe_changes":
                        pending = (route, request["correlation"])
                        continue
                    dealer.send(request["correlation"], operation, version=2)
                    response = dealer.receive(version=2)
                    raw = json.dumps(response).encode()
                    dealer.check(lib.zmq_send(router, route, len(route), 2))
                    dealer.check(lib.zmq_send(router, raw, len(raw), 0))
                    if operation["op"] == "inbox_next":
                        reads.append(response["result"])
                        initial_read.set()
            except BaseException as error:
                errors.append(error)
                ready.set()
            finally:
                lib.zmq_close(router)
                dealer.close()

        thread = threading.Thread(target=proxy, daemon=True)
        thread.start()
        assert ready.wait(5) and not errors, errors
        waiter = subprocess.Popen([str(BINARY), "wait-inbox", address, "b"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            assert initial_read.wait(5)
            assert reads == [{"message": None}]
            # The first read completed while the subscription acknowledgment is held.
            time.sleep(1.2)
            assert len(reads) == 1 and waiter.poll() is None
            message_id = service.call({"op": "send_message", "message": {"identity": "boundary",
                "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"},
                "body": "between read and subscription"}})["id"]
            release.set()
            output, error = waiter.communicate(timeout=5)
            assert waiter.returncode == 0, error
            assert json.loads(output)["id"] == message_id
            assert len(reads) == 2
            idle = subprocess.Popen([str(BINARY), "wait-inbox", address, "b", "--after", str(message_id)],
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            try:
                deadline = time.monotonic() + 5
                while len(reads) < 4 and time.monotonic() < deadline:
                    time.sleep(0.02)
                assert len(reads) == 4
                time.sleep(1.2)
                assert len(reads) == 4 and idle.poll() is None
            finally:
                idle.kill()
                idle.wait()
        finally:
            if waiter.poll() is None:
                waiter.kill()
                waiter.wait()
            stopped.set()
            thread.join(5)
        assert not thread.is_alive() and not errors, errors
    print("Idle read count and read-before-subscription race passed")


if __name__ == "__main__":
    main()
