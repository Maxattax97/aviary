#!/usr/bin/env python3
"""Compare independently built clients and services, including a legacy service.

Pass client, service, and legacy-service executable paths, followed by the
expected client and service revisions. All service databases are disposable.
"""
import json
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def compare(client, service, expected_client, expected_service):
    with tempfile.TemporaryDirectory(prefix="aviary-build-identity-") as directory:
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        address = f"127.0.0.1:{port}"
        process = subprocess.Popen(
            [str(service), "serve", str(Path(directory) / "state.sqlite"), address],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        try:
            deadline = time.monotonic() + 8
            while True:
                if process.poll() is not None:
                    raise AssertionError("service exited before listening")
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=0.1):
                        break
                except OSError:
                    if time.monotonic() >= deadline:
                        raise TimeoutError("service did not start")
                    time.sleep(0.02)
            result = subprocess.run([str(client), "build-info", "--service", address],
                                    check=True, text=True, capture_output=True, timeout=8)
            identity = json.loads(result.stdout)
            assert identity["client"]["revision"] == expected_client, identity
            if expected_service is None:
                assert identity["service"] is None, identity
            else:
                assert identity["service"]["revision"] == expected_service, identity
                assert identity["service"]["version"], identity
            socket_path = str(Path(directory) / "tmux.sock")
            def tmux(*args):
                return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket_path, *args],
                                      check=True, text=True, capture_output=True, timeout=5)
            try:
                tmux("new-session", "-d", "-s", "identity", "-x", "120", "-y", "24",
                     str(client), "tui", address)
                deadline = time.monotonic() + 8
                while "No decisions" not in tmux("capture-pane", "-p", "-t", "identity:").stdout:
                    if time.monotonic() >= deadline:
                        raise TimeoutError("terminal did not load")
                    time.sleep(0.05)
                tmux("send-keys", "-t", "identity:", "v")
                deadline = time.monotonic() + 8
                while "Pending decisions:" not in tmux("capture-pane", "-p", "-t", "identity:").stdout:
                    if time.monotonic() >= deadline:
                        raise TimeoutError("overview did not load")
                    time.sleep(0.05)
                tmux("send-keys", "-t", "identity:", "b")
                deadline = time.monotonic() + 8
                expected_lines = [f"Client revision: {expected_client}",
                                  f"Service revision: {expected_service or 'unknown'}"]
                while True:
                    screen = tmux("capture-pane", "-p", "-t", "identity:").stdout
                    if all(line in screen for line in expected_lines):
                        break
                    if time.monotonic() >= deadline:
                        raise AssertionError(f"build identities missing: {screen}")
                    time.sleep(0.05)
            finally:
                subprocess.run(["tmux", "-S", socket_path, "kill-server"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
        finally:
            process.terminate()
            process.wait(timeout=5)


def main():
    if len(sys.argv) != 6:
        raise SystemExit("usage: build_identity_running.py CLIENT SERVICE LEGACY CLIENT_REV SERVICE_REV")
    client, service, legacy = (Path(arg).resolve(strict=True) for arg in sys.argv[1:4])
    client_revision, service_revision = sys.argv[4:6]
    assert client_revision != service_revision
    compare(client, service, client_revision, service_revision)
    compare(client, legacy, client_revision, None)
    print("Distinct running client/service revisions and legacy fallback passed in CLI and tmux")


if __name__ == "__main__":
    main()
