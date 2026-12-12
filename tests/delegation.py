#!/usr/bin/env python3
"""Exercise structured delegation across independent local CLI processes."""
from concurrent.futures import ThreadPoolExecutor
import json
from support import Service
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        service.call({"op": "create_channel", "channel": {"name": "team", "members": ["a", "b"]}})
        service.call({"op": "publish_capabilities", "identity": "cap", "kind": "participant", "name": "b", "capabilities": ["review"]})
        assert service.call({"op": "discover_capabilities", "capability": "review"})["matches"][0]["name"] == "b"
        delegation = {"op": "delegate_work", "delegation": {"identity": "delegate", "channel": "team", "sender": "a", "recipient": "b", "work_key": "issue-42", "capability": "review", "task": "Review the change"}}
        receipt = service.call(delegation)
        assert service.call(delegation) == receipt
        request_id = receipt["id"]
        inbox = service.call({"op": "inbox_page", "participant": "b"})["messages"]
        request = next(item["message"] for item in inbox if item["id"] == request_id)
        assert request["body"] == "Review the change"
        assert json.loads(request["context"]) == {"kind": "delegation_request", "version": 1, "work_key": "issue-42", "capability": "review"}
        response = {"op": "respond_delegation", "response": {"identity": "response", "request_id": request_id, "sender": "b", "work_key": "issue-42", "status": "completed", "result": "Reviewed"}}
        assert service.run({"op": "respond_delegation", "response": dict(response["response"], work_key="wrong")}).returncode != 0
        assert service.run({"op": "respond_delegation", "response": dict(response["response"], sender="a")}).returncode != 0
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = [f.result() for f in [pool.submit(service.run, response), pool.submit(service.run, response)]]
        assert all(result.returncode == 0 for result in results)
        assert json.loads(results[0].stdout) == json.loads(results[1].stdout)
        assert service.run({"op": "respond_delegation", "response": dict(response["response"], result="changed")}).returncode != 0
        answer = service.call({"op": "get_message_response", "id": request_id})["response"]
        assert json.loads(answer["message"]["body"]) == {"kind": "delegation_response", "version": 1, "work_key": "issue-42", "status": "completed", "result": "Reviewed"}
        follow = service.call({"op": "send_peer_followup", "identity": "follow", "parent_id": answer["id"], "sender": "a", "body": "Clarify"})
        assert follow["root_id"] == request_id
        assert service.call({"op": "peer_exchange_page", "id": follow["id"]})["root_id"] == request_id
        stop(service)
        restart(service)
        assert service.call(response)["id"] == answer["id"]
        assert service.call({"op": "get_message_response", "id": request_id})["response"] == answer
    print("Structured delegation, correlated response, retry, follow-up and restart passed")


if __name__ == "__main__":
    main()
