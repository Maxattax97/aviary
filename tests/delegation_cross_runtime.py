#!/usr/bin/env python3
"""Exercise delegation between independent Python/libzmq and Rust clients."""
import json
from pathlib import Path
import subprocess
import sys
from support import Service
from terminal_reconnect import restart, stop

CLIENT = Path(__file__).resolve().parent.parent / "examples" / "delegation_agent.py"


def invoke(address, *args):
    result = subprocess.run([sys.executable, str(CLIENT), address, *map(str, args)], capture_output=True, text=True, timeout=15)
    if result.returncode:
        raise AssertionError(result.stderr)
    return json.loads(result.stdout)


def main():
    with Service() as service:
        service.call({"op":"create_channel", "channel":{"name":"team", "members":["python-agent", "rust-agent", "page-agent"]}})
        published = invoke(service.address, "publish", "python-cap", "python-agent", "review")
        assert invoke(service.address, "publish", "python-cap", "python-agent", "review") == published
        service.call({"op":"publish_capabilities", "identity":"rust-cap", "kind":"participant", "name":"rust-agent", "capabilities":["compile"]})
        python_match = service.call({"op":"discover_capabilities", "capability":"review"})["matches"]
        assert any(item["name"] == "python-agent" and item["availability"] == "unknown" for item in python_match)
        rust_match = invoke(service.address, "discover", "compile")["matches"]
        assert any(item["name"] == "rust-agent" and item["availability"] == "unknown" for item in rust_match)
        rust_request = {"op":"delegate_work", "delegation":{"identity":"rust-to-python", "channel":"team", "sender":"rust-agent", "recipient":"python-agent", "work_key":"review-42", "capability":"review", "task":"Review this"}}
        rust_receipt = service.call(rust_request)
        assert service.call(rust_request) == rust_receipt
        requests = invoke(service.address, "inbox", "python-agent")["requests"]
        assert [item["id"] for item in requests] == [rust_receipt["id"]]
        py_response = invoke(service.address, "respond", "py-response", rust_receipt["id"], "python-agent", "review-42", "completed", "Reviewed")
        assert invoke(service.address, "respond", "py-response", rust_receipt["id"], "python-agent", "review-42", "completed", "Reviewed") == py_response
        rust_result = service.call({"op":"get_message_response", "id":rust_receipt["id"]})["response"]
        assert rust_result["id"] == py_response["id"] and json.loads(rust_result["message"]["body"])["work_key"] == "review-42"
        py_receipt = invoke(service.address, "delegate", "py-to-rust", "team", "python-agent", "rust-agent", "build-9", "compile", "Compile this")
        assert invoke(service.address, "delegate", "py-to-rust", "team", "python-agent", "rust-agent", "build-9", "compile", "Compile this") == py_receipt
        assert invoke(service.address, "response", py_receipt["id"], "build-9") == {"request_id":py_receipt["id"], "response":None}
        rust_inbox = service.call({"op":"inbox_page", "participant":"rust-agent"})["messages"]
        assert any(item["id"] == py_receipt["id"] for item in rust_inbox)
        rust_reply = {"op":"respond_delegation", "response":{"identity":"rust-response", "request_id":py_receipt["id"], "sender":"rust-agent", "work_key":"build-9", "status":"completed", "result":"Built"}}
        rust_reply_receipt = service.call(rust_reply)
        result = invoke(service.address, "response", py_receipt["id"], "build-9")
        assert result["response_id"] == rust_reply_receipt["id"] and result["response"]["result"] == "Built"
        wrong = subprocess.run([sys.executable, str(CLIENT), service.address, "response", str(py_receipt["id"]), "wrong-key"], capture_output=True, text=True, timeout=15)
        assert wrong.returncode != 0 and "does not match" in wrong.stderr
        for number in range(25):
            service.call({"op":"send_message", "message":{"identity":f"ordinary-{number}", "channel":"team", "sender":"rust-agent", "target":{"kind":"participant", "name":"page-agent"}, "body":"x" * 40000}})
        paged_request = service.call({"op":"delegate_work", "delegation":{"identity":"paged-delegation", "channel":"team", "sender":"rust-agent", "recipient":"page-agent", "work_key":"page-1", "capability":"review", "task":"After ordinary messages"}})["id"]
        first_inbox = invoke(service.address, "inbox", "page-agent")
        assert first_inbox["requests"] == [] and first_inbox["next_offset"] is not None
        second_inbox = invoke(service.address, "inbox", "page-agent", "--offset", first_inbox["next_offset"])
        assert [item["id"] for item in second_inbox["requests"]] == [paged_request]
        for number in range(101):
            service.call({"op":"publish_capabilities", "identity":f"bulk-id-{number}", "kind":"participant", "name":f"bulk-agent-{number:03}", "capabilities":["bulk"]})
        first = invoke(service.address, "discover", "bulk")
        assert first["next_offset"] == 100
        second = invoke(service.address, "discover", "bulk", "--offset", first["next_offset"])
        bulk = first["matches"] + second["matches"]
        assert second["next_offset"] is None and len(bulk) == 101 and {item["name"] for item in bulk} == {f"bulk-agent-{n:03}" for n in range(101)}
        stop(service)
        restart(service)
        assert invoke(service.address, "response", py_receipt["id"], "build-9") == result
        assert service.call(rust_reply) == rust_reply_receipt
        assert invoke(service.address, "respond", "py-response", rust_receipt["id"], "python-agent", "review-42", "completed", "Reviewed") == py_response
    print("Python/libzmq and Rust clients discovered, delegated, replied and recovered across restart")


if __name__ == "__main__":
    main()
