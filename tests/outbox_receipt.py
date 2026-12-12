#!/usr/bin/env python3
"""A malformed receipt cannot turn an unknown outbox outcome into acceptance."""
import ctypes
import json
import socket
import threading
from pathlib import Path
from support import Service
from outbox import command
from zeromq_interop import Dealer


def main(kind="message"):
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        work = service.call({"op": "submit_work", "work": {"identity": "receipt-work", "body": "Work"}})["id"] if kind == "claim" else None
        message = service.call({"op": "send_message", "message": {"identity": "handling-request", "channel": "team", "sender": "b", "target": {"kind": "participant", "name": "a"}, "body": "Request", "expects_reply": True}})["id"] if kind == "handling" else None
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
                        if kind == "status":
                            response["result"]["status"] = "wrong"  # committed, but mismatched receipt
                        elif kind == "handling":
                            response["result"]["participant"] = "wrong"
                        elif kind == "capability":
                            response["result"]["capabilities"] = ["wrong"]
                        else:
                            response["result"] = {"id": 0}  # service really committed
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
        if kind == "rejection":
            operation = {"op": "report_delivery_rejection", "report": {"identity": "rejection-retry", "sender": "a", "recipient": "b", "submission_identity": "failed-send", "context": "work-42", "reason": "explicit rejection"}}
        elif kind == "claim":
            operation = {"op": "claim_work", "id": work, "participant": "a", "identity": "claim-retry"}
        elif kind == "status":
            operation = {"op": "report_agent_status", "identity": "status-retry", "agent": "a", "status": "busy"}
        elif kind == "handling":
            operation = {"op": "handle_message", "identity": "handling-retry", "id": message, "participant": "a", "reply": "Done"}
        elif kind == "capability":
            operation = {"op": "publish_capabilities", "identity": "capability-retry", "kind": "participant", "name": "a", "capabilities": ["review"]}
        else:
            operation = {"op": "send_message", "message": {"identity": "receipt-retry", "channel": "team", "sender": "a", "target": {"kind": "participant", "name": "b"}, "body": "One delivery"}}
        assert command("outbox-stage", path, address, json.dumps(operation)).returncode == 0
        original = path.read_bytes()
        first = command("outbox-send", path)
        assert first.returncode != 0 and "acceptance unknown" in first.stderr and not first.stdout
        assert path.read_bytes() == original
        second = command("outbox-send", path)
        assert second.returncode == 0, second.stderr
        receipt = json.loads(second.stdout)
        assert receipt["state"] == "accepted" and receipt["receipt"]["id"] > 0
        thread.join(10)
        assert not thread.is_alive() and not errors, errors
        if kind == "capability":
            matches = service.call({"op": "discover_capabilities", "capability": "review"})["matches"]
            assert len(matches) == 1 and matches[0]["name"] == "a"
        elif kind == "handling":
            response = service.call({"op": "get_message_response", "id": message})["response"]
            assert response["id"] == receipt["receipt"]["reply_id"] and response["message"]["body"] == "Done"
        elif kind == "status":
            agents = service.call({"op": "agent_status_page"})["agents"]
            assert any(item["agent"] == "a" and item["status"] == "busy" for item in agents)
        elif kind == "claim":
            item = service.call({"op": "get_work", "id": work})
            assert item["status"] == "claimed" and item["claimant"] == "a"
            assert receipt["receipt"]["id"] == work and receipt["receipt"]["current"]
        else:
            records = (service.call({"op": "notices_page"})["notices"] if kind == "rejection" else
                       service.call({"op": "inbox_page", "participant": "b"})["messages"])
            assert len(records) == 1 and records[0]["id"] == receipt["receipt"]["id"]
        assert path.read_bytes() == original
    print("Malformed committed receipt stays unknown; retry recovers one accepted record")


if __name__ == "__main__":
    main()
    main(kind="rejection")
    main(kind="claim")
    main(kind="status")
    main(kind="handling")
    main(kind="capability")
