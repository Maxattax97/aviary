#!/usr/bin/env python3
"""Inspect and explicitly revoke a standing approval in the terminal."""
from support import Service, Terminal
from terminal_reconnect import stop, restart


def main():
    with Service() as service:
        grant = {"op":"grant_standing_approval", "identity":"terminal-approval", "participant":"worker-a", "action_class":"push:project-one", "report_back":"Report outcome and revision"}
        ident = service.call(grant)["id"]
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("P Standing approvals")
            terminal.send("P")
            terminal.expect(f"Approval #{ident}")
            terminal.expect("Participant: worker-a")
            terminal.expect("Action class: push:project-one")
            terminal.expect("Report back: Report outcome and revision")
            terminal.send("r")
            terminal.expect("Revoke this approval?")
            terminal.send("\x1b")
            terminal.expect("r revoke")
            assert service.call({"op":"check_standing_approval", "participant":"worker-a", "action_class":"push:project-one"})["outcome"] == "standing_approval"
            terminal.send("r")
            terminal.expect("Revoke this approval?")
            terminal.send("\r")
            terminal.expect("revoked", timeout=10)
            service.wait_for(lambda: service.call({"op":"check_standing_approval", "participant":"worker-a", "action_class":"push:project-one"})["outcome"] == "no_standing_approval", "approval revoked")
            stop(service)
            restart(service)
            terminal.expect("Approval #", timeout=12)
            terminal.expect("revoked", timeout=12)
            terminal.send("q")
            terminal.expect("P Standing approvals")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    with Service() as service:
        for n in range(101):
            service.call({"op":"grant_standing_approval", "identity":f"page-grant-{n}", "participant":f"agent-{n:03}", "action_class":"class", "report_back":"report"})
        with Terminal(service, columns=40, rows=12) as terminal:
            terminal.expect("No decisions")
            terminal.send("v")
            terminal.expect("Standing approvals")
            terminal.send("P")
            terminal.expect("Participant: agent-000")
            terminal.send("n")
            terminal.expect("Participant: agent-100")
            terminal.send("b")
            terminal.expect("Participant: agent-000")
            terminal.send("r")
            terminal.expect("Revoke this approval?")
            terminal.send("\x1b")
            terminal.expect("j/k select")
            terminal.send("q")
            terminal.expect("Standing approvals")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Terminal inspected, cancelled, confirmed, paged and recovered standing approval revocation")


if __name__ == "__main__":
    main()
