#!/usr/bin/env python3
"""Create and inspect a linked decision correction in the terminal."""
import sqlite3
from pathlib import Path

from support import Service, Terminal
from terminal_reconnect import restart, stop


def main():
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-ui",
                                "agent": "agent-a", "question": "Proceed?", "options": ["yes"]}})["id"]
        with Terminal(service) as terminal:
            terminal.expect("Proceed?")
            terminal.send("H")
            terminal.expect("History | decisions")
            terminal.send("C")
            terminal.expect("Decision has no answer to correct")
            assert service.call({"op": "decision_corrections_page", "decision_id": decision})["corrections"] == []
            terminal.send("q")
            terminal.expect("Proceed?")
            terminal.send("\r")
            terminal.expect("No decisions")
            terminal.send(f"gd{decision}\r")
            terminal.expect("History | decisions")
            terminal.send("C")
            terminal.expect("Correct answer (no rollback)")
            terminal.expect(f"Decision #{decision} · to agent-a")
            terminal.expect("Original: yes")
            terminal.send("Use the revised plan")
            assert service.call({"op": "decision_corrections_page", "decision_id": decision})["corrections"] == []
            terminal.send("\r")
            terminal.expect("History | corrections")
            terminal.expect("unacknowledged (no receipt recorded)")
            terminal.expect("Use the revised plan")
            correction = service.call({"op": "decision_corrections_page", "decision_id": decision})["corrections"][0]
            assert correction["original_answer"]["value"] == "yes"
            service.call({"op": "acknowledge_correction", "identity": "ui-receipt",
                          "id": correction["id"], "participant": "agent-a"})
            terminal.expect("acknowledged at Unix")
            stop(service)
            terminal.expect("History unavailable")
            restart(service)
            terminal.expect("acknowledged at Unix")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    with Service() as service:
        decision = service.call({"op": "submit", "request": {"identity": "correction-read-failure",
                                "agent": "agent-a", "question": "Proceed?", "options": []}})["id"]
        service.call({"op": "answer_custom", "id": decision, "value": "yes"})
        service.call({"op": "submit_correction", "identity": "correction-read-record",
                      "decision_id": decision, "text": "Revised"})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send(f"gd{decision}\r")
            terminal.expect("History | decisions")
            terminal.send("4")
            terminal.expect("Revised")
            with sqlite3.connect(Path(service.directory.name) / "state.sqlite") as database:
                database.execute("DROP TABLE decision_corrections")
            terminal.send("R")
            terminal.expect("History unavailable")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Terminal correction target, pending rejection, receipt and restart passed")


if __name__ == "__main__":
    main()
