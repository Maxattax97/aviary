#!/usr/bin/env python3
"""Follow a verified tmux pane reference and reject an unavailable one."""
import os
import pty
import subprocess
import tempfile
import time
from pathlib import Path
from support import BINARY, Service


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-workspace-") as directory, Service() as service:
        socket = str(Path(directory) / "server.sock")
        def tmux(*args, check=True):
            return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args], capture_output=True, text=True, check=check, timeout=5)
        def wait_for(predicate, description):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                value = predicate()
                if value:
                    return value
                time.sleep(0.05)
            raise AssertionError(f"Timed out: {description}")
        client = extra_client = None
        extra_master = extra_slave = None
        master = slave = None
        try:
            tmux("new-session", "-d", "-s", "aviary", "-x", "100", "-y", "30", "sleep", "60")
            target = tmux("display-message", "-p", "-t", "aviary:", "#{pane_id}").stdout.strip()
            reference = tmux("display-message", "-p", "-t", target, "tmux-pane:#{start_time}:#{pane_id}:#{pane_pid}").stdout.strip()
            invalid = reference.rsplit(":", 1)[0] + ":0"
            tmux("new-session", "-d", "-s", "other", "sleep", "60")
            other = tmux("display-message", "-p", "-t", "other:", "#{pane_id}").stdout.strip()
            other_reference = tmux("display-message", "-p", "-t", other, "tmux-pane:#{start_time}:#{pane_id}:#{pane_pid}").stdout.strip()
            service.call({"op": "create_channel", "channel": {"name": "workspace", "members": ["agent", "operator"]}})
            for identity, context in (("Missing workspace", invalid), ("Other session", other_reference), ("Available workspace", "work-42\naviary-workspace=" + reference)):
                service.call({"op": "send_message", "message": {"identity": identity, "channel": "workspace", "sender": "agent", "target": {"kind": "participant", "name": "operator"}, "body": identity, "context": context, "expects_reply": identity == "Available workspace"}})
            aviary = tmux("new-window", "-P", "-F", "#{pane_id}", "-t", "aviary:", str(BINARY), "tui", service.address).stdout.strip()
            master, slave = pty.openpty()
            env = dict(os.environ, TERM="xterm-256color")
            env.pop("TMUX", None)
            client = subprocess.Popen(["tmux", "-S", socket, "attach-session", "-t", "aviary"], stdin=slave, stdout=slave, stderr=slave, env=env)
            def active():
                return tmux("list-clients", "-F", "#{pane_id}", check=False).stdout.strip()
            def screen():
                return tmux("capture-pane", "-p", "-t", aviary, check=False).stdout
            wait_for(lambda: active() == aviary, "client attaches to Aviary")
            wait_for(lambda: "No decisions" in screen(), "terminal starts")
            tmux("send-keys", "-t", aviary, "v")
            wait_for(lambda: "Awaiting responses" in screen(), "overview loads")
            tmux("send-keys", "-t", aviary, "w")
            wait_for(lambda: "work-42" in screen(), "awaiting response shows work context")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: active() == target, "waiting view switches to target pane")
            tmux("switch-client", "-t", aviary)
            wait_for(lambda: active() == aviary, "return to Aviary")
            tmux("send-keys", "-t", aviary, "H")
            wait_for(lambda: "Identity: Available workspace" in screen(), "message history loads")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: active() == target, "message history switches to root workspace")
            tmux("switch-client", "-t", aviary)
            wait_for(lambda: active() == aviary, "return to message history")
            tmux("send-keys", "-t", aviary, "q")
            wait_for(lambda: "work-42" in screen(), "return to waiting selection")
            tmux("send-keys", "-t", aviary, "q")
            wait_for(lambda: "No decisions" in screen(), "return to queue")
            tmux("send-keys", "-t", aviary, "i")
            wait_for(lambda: "Missing workspace" in screen(), "inbox loads")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: "Workspace unavailable" in screen(), "invalid reference rejected")
            assert active() == aviary
            tmux("send-keys", "-t", aviary, "l")
            wait_for(lambda: "Other session" in screen(), "select other-session message")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: "not in the current tmux session" in screen(), "other session rejected")
            assert active() == aviary
            tmux("send-keys", "-t", aviary, "l")
            wait_for(lambda: "Available workspace" in screen(), "select target message")
            extra_master, extra_slave = pty.openpty()
            extra_client = subprocess.Popen(["tmux", "-S", socket, "attach-session", "-t", "aviary"], stdin=extra_slave, stdout=extra_slave, stderr=extra_slave, env=env)
            wait_for(lambda: len(tmux("list-clients", "-F", "#{client_tty}").stdout.splitlines()) == 2, "second client attaches")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: "exactly one tmux client" in screen(), "ambiguous client rejected")
            assert all(line == aviary for line in tmux("list-clients", "-F", "#{pane_id}").stdout.splitlines())
            extra_client.terminate()
            extra_client.wait(timeout=5)
            wait_for(lambda: len(tmux("list-clients", "-F", "#{client_tty}").stdout.splitlines()) == 1, "second client detaches")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: active() == target, "client switches to exact target pane")
            assert active() == target
            tmux("switch-client", "-t", aviary)
            wait_for(lambda: active() == aviary, "return to inbox")
            tmux("send-keys", "-t", aviary, "q")
            wait_for(lambda: "No decisions" in screen(), "return to decision queue")
            decision = service.call({"op": "submit", "request": {"identity": "workspace-decision", "agent": "agent", "question": "Workspace decision", "options": ["Yes"], "context": "work-42\naviary-workspace=" + reference}})["id"]
            wait_for(lambda: "Workspace decision" in screen(), "decision loads")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: active() == target, "decision queue switches to target pane")
            tmux("switch-client", "-t", aviary)
            wait_for(lambda: active() == aviary, "return to decision")
            tmux("send-keys", "-t", aviary, "H")
            wait_for(lambda: "Identity: workspace-decision" in screen(), "decision history loads")
            tmux("send-keys", "-t", aviary, "O")
            wait_for(lambda: active() == target, "decision history switches to root workspace")
            assert service.call({"op": "get", "id": decision})["answer"] is None
        finally:
            if extra_client is not None and extra_client.poll() is None:
                extra_client.terminate()
                extra_client.wait(timeout=5)
            if extra_master is not None: os.close(extra_master)
            if extra_slave is not None: os.close(extra_slave)
            if client is not None and client.poll() is None:
                client.terminate()
                try:
                    client.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    client.kill()
                    client.wait(timeout=5)
            if master is not None: os.close(master)
            if slave is not None: os.close(slave)
            tmux("kill-server", check=False)
    print("Verified tmux reference opened exact pane; unavailable reference did not switch")


if __name__ == "__main__":
    main()
