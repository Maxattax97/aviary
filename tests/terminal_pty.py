#!/usr/bin/env python3
"""Exercise real keyboard interactions against an isolated Aviary service."""

from support import Service, Terminal


def submit(service: Service, request: dict) -> int:
    return service.call({"op": "submit", "request": request})["id"]


def queue_ids(service: Service, operation: str) -> list[int]:
    return [item["id"] for item in service.call({"op": operation})["requests"]]


def exercise_answers(service: Service) -> None:
    expected = {
        "recommended": {"type": "suggested", "index": 1, "value": "Yes"},
        "other": {"type": "suggested", "index": 0, "value": "No"},
        "custom": {"type": "custom", "value": "CustomX"},
    }
    for case, answer in expected.items():
        request = {
            "identity": case,
            "agent": "agent",
            "question": f"Choose {case}",
            "options": ["No", "Yes"],
            "recommendation": 1,
            "reason": "Ready",
        }
        if case == "custom":
            request = {
                "identity": case,
                "agent": "agent",
                "question": "Choose custom",
                "options": [],
            }
        request_id = submit(service, request)
        with Terminal(service) as terminal:
            terminal.expect(f"Choose {case}")
            assert service.call({"op": "get", "id": request_id})["answer"] is None
            terminal.send(
                {"recommended": "\r", "other": "2\r", "custom": "j\rCustom 鳥\x1b[D\x1b[3~\x7fX\r"}[case]
            )
            service.wait_for(
                lambda: service.call({"op": "get", "id": request_id})["answer"]
                == answer,
                f"{case} answer",
            )
            terminal.quit()
    print("Recommended, alternate and custom answers passed")


def exercise_deferral(service: Service) -> None:
    request_id = submit(
        service,
        {
            "identity": "deferred",
            "agent": "agent",
            "question": "Defer this",
            "options": ["Yes"],
            "recommendation": 0,
            "reason": "Ready",
            "importance": 1,
        },
    )
    with Terminal(service) as terminal:
        terminal.expect("Defer this")
        terminal.send("d")
        service.wait_for(lambda: len(service.call({"op": "decision_events", "agent": "agent"})["events"]) == 1, "deferral event")
        terminal.expect("Decision deferred; notice recorded")
        assert service.call({"op": "get", "id": request_id})["answer"] is None
        assert queue_ids(service, "decision_queue") == [request_id]
        terminal.quit()
    with Terminal(service) as terminal:
        terminal.expect("Defer this")
        terminal.send("p5")
        service.wait_for(lambda: service.call({"op": "decision_queue"})["requests"][0]["importance"] == 5, "priority override")
        terminal.expect("Importance: 5")
        terminal.quit()
    service.call({"op": "answer", "id": request_id, "index": 0})
    print("Deferral remains pending, records notice, and survives reopening")


def exercise_context(service: Service) -> int:
    request_id = submit(
        service,
        {
            "identity": "details",
            "agent": "agent",
            "question": "Detail check",
            "options": ["Yes"],
            "recommendation": 0,
            "reason": "Ready",
            "explanation": "Why this matters",
            "context": "A" * 430 + " END-CONTEXT",
        },
    )
    with Terminal(service) as terminal:
        terminal.expect("Why this matters")
        terminal.send("c")
        terminal.expect("page 1/")
        terminal.send("jj")
        terminal.expect("END-CONTEXT")
        terminal.send("q")
        terminal.expect("Detail check")
        assert service.call({"op": "get", "id": request_id})["answer"] is None
        terminal.quit()
    print("Explanation and paged context passed")
    return request_id


def exercise_instructions(service: Service) -> None:
    with Terminal(service) as terminal:
        terminal.expect("Detail check")
        terminal.send("m")
        terminal.expect("Compose instruction")
        terminal.send("Start work?")
        terminal.send("\x1b[D" * 5 + "very ")
        terminal.send("\x1b[C\x1b[Dgood ")
        terminal.send("\x07")
        terminal.expect("Keyboard help")
        terminal.send("\x1b")
        assert b"Start very good work?" in terminal.expect("Compose instruction")
        review = terminal.expect("Destination: all")
        assert b"group" in review and b"Start very good work?" in review
        assert service.call({"op": "inbox", "participant": "a"})["messages"] == []
        terminal.send("\r")
        terminal.expect("Rejected:")
        service.join_all("a", "b")
        terminal.send("\r")
        terminal.expect("Instruction sent")
        terminal.send("m")
        terminal.expect("Compose instruction")
        terminal.send("Second instruction")
        terminal.expect("Destination: all")
        terminal.send("\r")
        terminal.expect("Instruction sent")
        inbox_a = service.call({"op": "inbox", "participant": "a"})["messages"]
        inbox_b = service.call({"op": "inbox", "participant": "b"})["messages"]
        expected = ["Start very good work?", "Second instruction"]
        assert [item["message"]["body"] for item in inbox_a] == expected
        assert [item["message"]["body"] for item in inbox_b] == expected
        assert len({item["message"]["identity"] for item in inbox_a}) == 2
        terminal.quit()
    print("Confirmed group instructions and retry after rejection passed")


def exercise_large_decision_queue(service: Service, request_id: int) -> None:
    service.call({"op": "answer", "id": request_id, "index": 0})
    large = "x" * 120_000
    request_ids = []
    for number in range(10):
        request_ids.append(
            submit(
                service,
                {
                    "identity": f"large-request-{number}",
                    "agent": "agent",
                    "question": f"Queue item {number}",
                    "options": [],
                    "context": large,
                },
            )
        )
    with Terminal(service) as terminal:
        terminal.expect("Queue item 0")
        terminal.send("\t")
        terminal.expect("[Decisions]")
        for index in range(1, 8):
            terminal.send("j")
            terminal.expect(f"Question: Queue item {index}")
        terminal.send("l" * 2)
        terminal.expect("Queue item 9")
        terminal.send("h" * 2)
        terminal.expect("Queue item 7")
        terminal.send("k")
        terminal.expect("Question: Queue item 6")
        terminal.send("l")
        terminal.expect("Queue item 7")
        terminal.send("l" * 2)
        terminal.expect("Queue item 9")
        for earlier_id in request_ids[:7]:
            service.call({"op": "answer_custom", "id": earlier_id, "value": "done"})
        terminal.send("h")
        terminal.expect("Question: Queue item 8")
        terminal.quit()
    print("Terminal navigated decision data above the frame limit")


def exercise_concurrent_answer() -> None:
    with Service() as service:
        request_id = submit(service, {"identity": "concurrent-answer", "agent": "worker", "question": "Concurrent decision", "options": []})
        with Terminal(service) as terminal:
            terminal.expect("Concurrent decision")
            terminal.send("j\rmy draft")
            terminal.expect("my draft")
            service.call({"op": "answer_custom", "id": request_id, "value": "other answer"})
            terminal.send("\r")
            terminal.expect("Rejected: request already answered")
            assert service.call({"op": "get", "id": request_id})["answer"]["value"] == "other answer"
            terminal.send("\x1b")
            terminal.expect("No decisions")
            terminal.quit()
    print("Concurrent answer is rejected without replacing the existing answer")


def exercise_unsuitable_channel() -> None:
    with Service() as service:
        channel = {"name": "all", "members": ["operator"]}
        service.call({"op": "create_channel", "channel": channel})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("m")
            terminal.expect("Compose instruction")
            terminal.send("Cannot deliver\r")
            terminal.expect("Destination: all")
            terminal.send("\r")
            terminal.expect("Rejected:")
            assert service.call({"op": "create_channel", "channel": channel})["channel"] == channel
            assert service.run({"op": "create_channel", "channel": {"name": "all", "members": ["operator", "worker"]}}).returncode != 0
            assert not service.call({"op": "inbox", "participant": "worker"})["messages"]
            terminal.send("\x1b")
            terminal.expect("Discard this")
            terminal.send("y")
            terminal.expect("No decisions")
            terminal.quit()
    print("Unsuitable all channel is rejected without membership changes")


def main() -> None:
    with Service() as service:
        exercise_answers(service)
        exercise_deferral(service)
        request_id = exercise_context(service)
        exercise_instructions(service)
        exercise_large_decision_queue(service, request_id)
    exercise_concurrent_answer()
    exercise_unsuitable_channel()


if __name__ == "__main__":
    main()
