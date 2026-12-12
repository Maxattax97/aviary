#!/usr/bin/env python3
"""Page large retained claim results without losing generation order."""
import json
import subprocess
from support import BINARY, Service
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        service.call({"op": "set_work_policy", "policy": "multiple"})
        work = service.call({"op": "submit_work", "work": {"identity": "paged-work", "body": "Review"}})["id"]
        for i in range(101):
            old = service.call({"op": "claim_work", "id": work, "participant": f"old-{i}", "identity": f"old-claim-{i}"})
            service.call({"op": "release_work", "id": work, "participant": f"old-{i}", "generation": old["generation"], "identity": f"old-release-{i}"})
        claims = [service.call({"op": "claim_work", "id": work, "participant": f"agent-{i}", "identity": f"claim-{i}"}) for i in range(5)]
        result = "x" * 800_000
        for i, claim in enumerate(claims):
            operation = {"op": "resolve_work", "id": work, "participant": f"agent-{i}", "generation": claim["generation"], "identity": f"complete-{i}", "result": result}
            response = subprocess.run([str(BINARY), "call", service.address, "-"], input=json.dumps(operation), text=True, capture_output=True, timeout=15)
            assert response.returncode == 0, response.stderr
        assert service.run({"op": "get_work", "id": work}).returncode != 0
        summary = service.call({"op": "get_work_summary", "id": work})
        assert summary["work"]["body"] == "Review" and summary["status"] == "resolved" and summary["policy"] == "multiple"
        stop(service)
        restart(service)
        cursor, found, pages = 0, [], 0
        while True:
            page = service.call({"op": "work_claims_page", "id": work, "after": cursor})
            assert page["id"] == work and page["policy"] == "multiple" and page["status"] == "resolved" and page["history_complete"]
            found.extend(page["claims"])
            pages += 1
            if page["next_after"] is None:
                break
            assert page["next_after"] > cursor
            cursor = page["next_after"]
        assert pages > 2 and len(found) == 106
        assert all(item["state"] == "released" for item in found[:101])
        assert [item["generation"] for item in found[-5:]] == [item["generation"] for item in claims]
        assert all(item["state"] == "completed" and item["result"] == result for item in found[-5:])
        assert not service.call({"op": "work_claims_page", "id": work, "after": cursor + 100})["claims"]
        assert service.run({"op": "work_claims_page", "id": work, "after": -1}).returncode != 0
        assert service.run({"op": "work_claims_page", "id": 999999}).returncode != 0
        service.call({"op": "set_work_policy", "policy": "single"})
        single = service.call({"op": "submit_work", "work": {"identity": "single-paged", "body": "One"}})["id"]
        assert service.call({"op": "work_claims_page", "id": single})["claims"] == []
        claim = service.call({"op": "claim_work", "id": single, "participant": "a", "identity": "single-claim-paged"})
        page = service.call({"op": "work_claims_page", "id": single})
        assert not page["history_complete"] and page["claims"][0]["state"] == "active" and page["claims"][0]["generation"] == claim["generation"]
        service.call({"op": "resolve_work", "id": single, "participant": "a", "generation": claim["generation"], "identity": "single-complete-paged", "result": "Done"})
        assert service.call({"op": "work_claims_page", "id": single})["claims"][0]["result"] == "Done"
    print("Paged large and single-policy claims recovered after restart")


if __name__ == "__main__":
    main()
