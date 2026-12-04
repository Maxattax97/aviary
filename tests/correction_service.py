#!/usr/bin/env python3
"""Exercise durable corrections, receipts, retries, and bounded discovery."""
import json
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor

from support import BINARY, Service
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-decision",
                                "agent": "agent-a", "question": "Proceed?", "options": ["yes", "no"]}})["id"]
        correction = {"op": "submit_correction", "identity": "correction-one",
                      "decision_id": decision, "text": "Please use no instead."}
        assert service.run(correction).returncode != 0
        service.call({"op": "answer", "id": decision, "index": 0})
        correction_id = service.call(correction)["id"]
        assert service.call(correction)["id"] == correction_id
        assert service.run(dict(correction, text="different")).returncode != 0
        original = service.call({"op": "get", "id": decision})["answer"]
        record = service.call({"op": "get_correction", "id": correction_id})
        assert record["original_answer"] == original and original["value"] == "yes"
        assert record["recipient"] == "agent-a" and record["acknowledged_at"] is None
        assert service.call({"op": "corrections_page", "recipient": "unrelated"})["corrections"] == []
        assert service.call({"op": "decision_corrections_page", "decision_id": decision})["corrections"] == [record]
        assert service.run({"op": "decision_corrections_page", "decision_id": 999999}).returncode != 0
        receipt = {"op": "acknowledge_correction", "identity": "correction-receipt", "id": correction_id,
                   "participant": "agent-a"}
        assert service.run(dict(receipt, participant="wrong")).returncode != 0
        accepted = service.call(receipt)
        assert service.call(receipt) == accepted and accepted["acknowledged_at"] is not None
        assert service.run(dict(receipt, participant="wrong")).returncode != 0
        assert service.call({"op": "get_correction", "id": correction_id})["acknowledged_at"] == accepted["acknowledged_at"]

        lost = {"op": "submit_correction", "identity": "correction-lost", "decision_id": decision,
                "text": "Follow the revised plan."}
        dealer = Dealer(service.address)
        try:
            dealer.send("discard-correction-receipt", lost, version=2)
            service.wait_for(lambda: len(service.call({"op": "corrections_page", "recipient": "agent-a"})["corrections"]) == 2,
                             "correction commit")
        finally:
            dealer.close()
        lost_id = service.call(lost)["id"]
        lost_receipt = {"op": "acknowledge_correction", "identity": "lost-correction-receipt",
                        "id": lost_id, "participant": "agent-a"}
        dealer = Dealer(service.address)
        try:
            dealer.send("discard-correction-ack", lost_receipt, version=2)
            service.wait_for(lambda: service.call({"op": "get_correction", "id": lost_id})["acknowledged_at"] is not None,
                             "correction acknowledgment commit")
        finally:
            dealer.close()
        lost_time = service.call({"op": "get_correction", "id": lost_id})["acknowledged_at"]
        stop(service)
        restart(service)
        assert service.call(lost)["id"] == lost_id
        assert service.call(receipt) == accepted
        assert service.call(lost_receipt)["acknowledged_at"] == lost_time
        page = service.call({"op": "corrections_page", "recipient": "agent-a", "after": correction_id})
        assert [item["id"] for item in page["corrections"]] == [lost_id]
        assert page["corrections"][0]["acknowledged_at"] == lost_time
        assert service.call({"op": "get", "id": decision})["answer"] == original
        waiter = subprocess.Popen([str(BINARY), "wait-correction", service.address, "agent-a", "--after", str(lost_id)],
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            time.sleep(0.25)
            assert waiter.poll() is None
            third = service.call({"op": "submit_correction", "identity": "correction-live",
                                 "decision_id": decision, "text": "A later correction."})["id"]
            output, error = waiter.communicate(timeout=10)
            assert waiter.returncode == 0, error
            assert json.loads(output)["id"] == third
        finally:
            if waiter.poll() is None:
                waiter.kill()
                waiter.wait()

        raced_decision = service.call({"op": "submit", "request": {"identity": "correction-race-decision",
                                      "agent": "agent-a", "question": "Race?", "options": []}})["id"]
        raced_correction = {"op": "submit_correction", "identity": "correction-race",
                            "decision_id": raced_decision, "text": "Revised after answer."}
        with ThreadPoolExecutor(max_workers=2) as executor:
            answer_future = executor.submit(service.run, {"op": "answer_custom", "id": raced_decision, "value": "initial"})
            correction_future = executor.submit(service.run, raced_correction)
            answer_result, correction_result = answer_future.result(), correction_future.result()
        assert answer_result.returncode == 0, answer_result.stderr
        if correction_result.returncode:
            raced_id = service.call(raced_correction)["id"]
        else:
            raced_id = json.loads(correction_result.stdout)["id"]
        assert service.call({"op": "get_correction", "id": raced_id})["original_answer"]["value"] == "initial"
        with ThreadPoolExecutor(max_workers=2) as executor:
            receipts = list(executor.map(service.call, [
                {"op": "acknowledge_correction", "identity": "race-ack-a", "id": raced_id, "participant": "agent-a"},
                {"op": "acknowledge_correction", "identity": "race-ack-b", "id": raced_id, "participant": "agent-a"},
            ]))
        assert receipts[0] == receipts[1]

    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-pages",
                                "agent": "agent-a", "question": "Proceed?", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "original"})
        ids = []
        for index in range(3):
            operation = {"op": "submit_correction", "identity": f"large-correction-{index}",
                         "decision_id": decision, "text": "x" * 350_000}
            result = subprocess.run([str(BINARY), "call", service.address, "-"], input=json.dumps(operation),
                                    text=True, capture_output=True, timeout=15, check=True)
            ids.append(json.loads(result.stdout)["id"])
        first = service.call({"op": "corrections_page", "recipient": "agent-a"})
        assert [item["id"] for item in first["corrections"]] == ids[:2]
        assert first["next_after"] == ids[1]
        second = service.call({"op": "corrections_page", "recipient": "agent-a", "after": first["next_after"]})
        assert [item["id"] for item in second["corrections"]] == ids[2:]
        assert second["next_after"] is None
        history = service.call({"op": "decision_corrections_page", "decision_id": decision})
        assert [item["id"] for item in history["corrections"]] == ids[:2] and history["next_offset"] == 2
    print("Corrections, receipt retries, restart recovery and bounded pages passed")


if __name__ == "__main__":
    main()
