#!/usr/bin/env python3
"""Minimal independent operator client for Aviary's provisional v2 wire protocol.

Requires Python 3 and system libzmq. See docs/cli.md for the protocol and trust model.
"""
import argparse
import ctypes
import ctypes.util
import json
import sys
import uuid

MAX_REQUEST = 1_048_576
MAX_RESPONSE = 3 * MAX_REQUEST


class Client:
    def __init__(self, address):
        name = ctypes.util.find_library("zmq")
        if not name:
            raise RuntimeError("system libzmq is required")
        self.lib = ctypes.CDLL(name)
        p = ctypes.c_void_p
        self.lib.zmq_ctx_new.restype = p
        self.lib.zmq_ctx_term.argtypes = [p]
        self.lib.zmq_socket.argtypes = [p, ctypes.c_int]
        self.lib.zmq_socket.restype = p
        self.lib.zmq_close.argtypes = [p]
        self.lib.zmq_connect.argtypes = [p, ctypes.c_char_p]
        self.lib.zmq_setsockopt.argtypes = [p, ctypes.c_int, p, ctypes.c_size_t]
        self.lib.zmq_getsockopt.argtypes = [p, ctypes.c_int, p, ctypes.POINTER(ctypes.c_size_t)]
        self.lib.zmq_send.argtypes = [p, p, ctypes.c_size_t, ctypes.c_int]
        self.lib.zmq_recv.argtypes = [p, p, ctypes.c_size_t, ctypes.c_int]
        self.lib.zmq_errno.restype = ctypes.c_int
        self.lib.zmq_strerror.argtypes = [ctypes.c_int]
        self.lib.zmq_strerror.restype = ctypes.c_char_p
        self.context = self.lib.zmq_ctx_new()
        if not self.context:
            raise RuntimeError("cannot create ZeroMQ context")
        self.socket = self.lib.zmq_socket(self.context, 5)  # DEALER
        if not self.socket:
            self.close()
            raise RuntimeError("cannot create ZeroMQ socket")
        try:
            for option, value in ((17, 0), (27, 10000), (28, 10000)):  # linger, receive/send timeout
                n = ctypes.c_int(value)
                self.check(self.lib.zmq_setsockopt(self.socket, option, ctypes.byref(n), ctypes.sizeof(n)))
            self.check(self.lib.zmq_connect(self.socket, ("tcp://" + address).encode()))
        except BaseException:
            self.close()
            raise

    def check(self, result):
        if result < 0:
            raise RuntimeError("ZeroMQ: " + self.lib.zmq_strerror(self.lib.zmq_errno()).decode())
        return result

    def call(self, operation):
        correlation = uuid.uuid4().hex
        frame = json.dumps({"version": 2, "correlation": correlation, "operation": operation}, ensure_ascii=False).encode()
        if len(frame) > MAX_REQUEST:
            raise ValueError("request exceeds wire limit")
        buf = ctypes.create_string_buffer(frame)
        if self.check(self.lib.zmq_send(self.socket, buf, len(frame), 0)) != len(frame):
            raise RuntimeError("incomplete send; acceptance unknown")
        buf = ctypes.create_string_buffer(MAX_RESPONSE + 1)
        size = self.check(self.lib.zmq_recv(self.socket, buf, len(buf), 0))
        more = ctypes.c_int()
        length = ctypes.c_size_t(ctypes.sizeof(more))
        self.check(self.lib.zmq_getsockopt(self.socket, 13, ctypes.byref(more), ctypes.byref(length)))
        if size > MAX_RESPONSE or more.value:
            raise RuntimeError("invalid response frame")
        reply = json.loads(buf.raw[:size])
        if reply.get("version") != 2 or reply.get("correlation") != correlation or not isinstance(reply.get("result"), dict):
            raise RuntimeError("invalid response envelope")
        result = reply["result"]
        if "error" in result:
            raise RuntimeError("service: " + str(result["error"]))
        return result

    def close(self):
        if self.socket:
            self.lib.zmq_close(self.socket)
            self.socket = None
        if self.context:
            self.lib.zmq_ctx_term(self.context)
            self.context = None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("address", help="trusted service host:port")
    commands = parser.add_subparsers(dest="command", required=True)
    listing = commands.add_parser("list", help="read one pending queue page")
    listing.add_argument("--offset", type=int, default=0)
    inspect = commands.add_parser("inspect", help="find one pending decision and its full context")
    inspect.add_argument("id", type=int)
    answer = commands.add_parser("answer", help="answer with the original zero-based option index")
    answer.add_argument("id", type=int)
    answer.add_argument("index", type=int)
    custom = commands.add_parser("answer-custom", help="answer with explicit custom text")
    custom.add_argument("id", type=int)
    custom.add_argument("value")
    args = parser.parse_args()
    client = Client(args.address)
    try:
        if args.command == "list":
            result = client.call({"op": "decision_queue", "offset": args.offset})
        elif args.command == "inspect":
            offset = 0
            while True:
                page = client.call({"op": "decision_queue", "offset": offset})
                match = next((item for item in page["requests"] if item["id"] == args.id), None)
                if match is not None:
                    result = match
                    break
                following = page["next_offset"]
                if following is None:
                    raise RuntimeError("pending decision not found; queue may have changed")
                if following <= offset:
                    raise RuntimeError("invalid page cursor")
                offset = following
        elif args.command == "answer":
            result = client.call({"op": "answer", "id": args.id, "index": args.index})
        else:
            result = client.call({"op": "answer_custom", "id": args.id, "value": args.value})
        print(json.dumps(result, ensure_ascii=False, indent=2))
    finally:
        client.close()


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, ValueError, KeyError) as exc:
        print(f"{exc}; if an answer was attempted it may have committed; check its status before retrying", file=sys.stderr)
        sys.exit(1)
