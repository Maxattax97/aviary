#!/usr/bin/env python3
"""Check reported rejection durability and unchanged retry after lost receipt."""
from support import Service
from terminal_reconnect import restart, stop
from zeromq_interop import Dealer


def main():
    with Service() as service:
        report = {"op": "report_delivery_rejection", "report": {"identity": "failure-report", "sender": "a", "recipient": "b", "submission_identity": "failed-request", "context": "task 1", "reason": "Explicit invalid request rejection"}}
        invalid = {"op": report["op"], "report": dict(report["report"], context=" ")}
        assert service.run(invalid).returncode != 0
        dealer = Dealer(service.address)
        try:
            dealer.send("drop-receipt", report, version=2)
            service.wait_for(lambda: len(service.call({"op": "notices_page"})["notices"]) == 1, "rejection notice")
        finally:
            dealer.close()
        receipt = service.call(report)
        assert service.call(report) == receipt
        conflict = {"op": report["op"], "report": dict(report["report"], recipient="other")}
        assert service.run(conflict).returncode != 0
        notices = service.call({"op": "notices_page"})["notices"]
        assert len(notices) == 1 and notices[0]["id"] == receipt["id"]
        notice = notices[0]["notice"]
        assert notice["agent"] == "a" and notice["work"] == "Reported delivery rejection"
        assert all(text in notice["result"] for text in ("b", "failed-request", "task 1", "Explicit invalid request rejection"))
        stop(service)
        restart(service)
        assert service.call(report) == receipt
        assert len(service.call({"op": "notices_page"})["notices"]) == 1
    print("Reported rejection validation, lost receipt, retry and restart passed")


if __name__ == "__main__":
    main()
