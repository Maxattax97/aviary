#!/usr/bin/env python3
"""Wheel selection and scrolling in the overview without activating actions."""
from support import Service, Terminal
from mouse_wheel import snapshot, wheel, wait_for_change, assert_wheel_inert, wheel_until_boundary


def main():
    with Service() as service:
        service.call({"op":"create_channel", "channel":{"name":"team", "members":["a", "b"]}})
        service.call({"op":"send_message", "message":{"identity":"waiting-wheel", "channel":"team", "sender":"a", "target":{"kind":"participant", "name":"b"}, "body":" ".join(f"WAIT-{n:03}" for n in range(200)), "expects_reply":True}})
        service.call({"op":"set_source_feedback", "identity":"wheel-feedback", "source":"a", "unhelpful":True, "note":" ".join(f"SOURCE-{n:03}" for n in range(100))})
        shared = []
        for n in range(7):
            shared.append(service.call({"op":"submit_work", "work":{"identity":f"shared-{n}", "body":f"Shared item {n}"}})["id"])
            service.call({"op":"create_project", "id":f"project-{n}", "description":" ".join(f"PROJECT-{n}-{i:03}" for i in range(100)), "status":"in_progress", "priority":1})
            service.call({"op":"report_independent_work", "identity":f"work-report-{n}", "work_key":f"work-{n}", "description":f"Work item {n}", "update":" ".join(f"WORK-{n}-{i:03}" for i in range(100))})
            service.call({"op":"report_agent_status", "identity":f"agent-report-{n}", "agent":f"agent-{n}", "status":"working"})
        with Terminal(service) as terminal:
            terminal.expect("No decisions")
            terminal.send("vp")
            terminal.expect("project-0")
            before = snapshot(terminal)
            assert_wheel_inert(terminal, True, 10, 0, before)
            wheel(terminal, True, 10, 3)
            after = wait_for_change(terminal, before)
            assert ">   1     project-3" in after, after
            bottom = wheel_until_boundary(terminal, True, 10, 3)
            assert ">   1     project-6" in bottom, bottom
            assert_wheel_inert(terminal, True, 10, 3, bottom)
            terminal.send("p")
            terminal.expect("Overview")
            terminal.send("i")
            terminal.expect("@work-0")
            before = snapshot(terminal)
            wheel(terminal, True, 10, 2)
            after = wait_for_change(terminal, before)
            assert "> " in after and "@work-3" in next(line for line in after.splitlines() if line.startswith("> ")), after
            bottom = wheel_until_boundary(terminal, True, 10, 2)
            assert "@work-6" in next(line for line in bottom.splitlines() if line.startswith("> ")), bottom
            assert_wheel_inert(terminal, True, 10, 2, bottom)
            before = snapshot(terminal)
            wheel(terminal, True, 10, 10)
            wait_for_change(terminal, before)
            terminal.send("i")
            terminal.expect("Overview")
            terminal.send("s")
            terminal.expect("Shared item 0")
            before = snapshot(terminal)
            wheel(terminal, True, 10, 1)
            after = wait_for_change(terminal, before)
            assert f"#{shared[3]}" in next(line for line in after.splitlines() if line.startswith("> ")), after
            terminal.send("s")
            terminal.expect("Overview")
            terminal.send("z")
            terminal.expect("Source: a")
            before = snapshot(terminal)
            wheel(terminal, True, 10, 5)
            wait_for_change(terminal, before)
            terminal.send("z")
            terminal.expect("Overview")
            terminal.send("w")
            terminal.expect("WAIT-000")
            before = snapshot(terminal)
            wheel(terminal, True, 10, 5)
            after = wait_for_change(terminal, before)
            assert after != before
            terminal.send("w")
            terminal.expect("Overview")
            terminal.send("a")
            terminal.expect("agent-0")
            before = snapshot(terminal)
            wheel(terminal, True, 10, 5)
            wait_for_change(terminal, before)
            terminal.send("a")
            terminal.expect("Overview")
            terminal.send("q")
            terminal.expect("No decisions")
            terminal.quit()
    print("Overview wheel navigated projects, independent work, waiting details and agent status")


if __name__ == "__main__":
    main()
