"""Shared process and pseudo-terminal helpers for Aviary smoke tests."""

from __future__ import annotations

import json
import codecs
import re
import fcntl
import struct
import os
from pathlib import Path
import pty
import select
import socket
import subprocess
import tempfile
import termios
import time
import unicodedata
from types import TracebackType
from typing import Any, Callable

ROOT = Path(__file__).resolve().parent.parent
BINARY = ROOT / "target" / "debug" / "aviary"


def remove_post_v9_schema(db: Any) -> None:
    """Prepare a current disposable database for a pre-schema-10 fixture."""
    db.execute("DROP TRIGGER IF EXISTS timeline_deferral")
    db.execute("DROP TRIGGER IF EXISTS timeline_recipient_insert")
    db.execute("DROP TRIGGER IF EXISTS timeline_recipient_update")
    db.execute("DROP TRIGGER timeline_correction")
    db.execute("DROP TRIGGER timeline_correction_ack")
    db.execute("DROP TRIGGER timeline_answer")
    db.execute("DROP TRIGGER timeline_dismiss")
    db.execute("DROP TRIGGER timeline_decision")
    db.execute("DROP TRIGGER timeline_message")
    db.execute("DROP TRIGGER timeline_notice")
    db.execute("DROP TABLE timeline_records")
    db.execute("DROP TABLE source_feedback")
    db.execute("DROP TABLE capability_reports")
    db.execute("DROP TRIGGER notice_order_insert")
    db.execute("DROP TABLE notice_order")
    for (name,) in db.execute("SELECT name FROM sqlite_master WHERE type='trigger' AND name LIKE 'seen_%'").fetchall():
        db.execute('DROP TRIGGER "' + name.replace('"', '""') + '"')
    db.execute("DROP TABLE standing_approvals")
    db.execute("DROP TABLE primary_objective")
    db.execute("DROP TABLE operator_record_revisions")
    db.execute("DROP TABLE peer_followups")
    db.execute("DROP TABLE decision_corrections")
    db.execute("DROP TABLE resurfacing_anchors")
    db.execute("DROP TABLE resurfacing_policy")
    db.execute("DROP TABLE independent_work_reports")
    db.execute("DROP TABLE shared_work_reports")
    db.execute("ALTER TABLE requests DROP COLUMN received_at")
    db.execute("ALTER TABLE completion_notices DROP COLUMN received_at")


def remove_post_v24_schema(db: Any) -> None:
    """Remove schema 25-26 state when preparing a legacy fixture."""
    db.execute("DROP TRIGGER IF EXISTS timeline_deferral")
    definitions = []
    for name in ("seen_attention_insert", "seen_attention_update", "seen_attention_delete"):
        sql = db.execute("SELECT sql FROM sqlite_master WHERE type='trigger' AND name=?", (name,)).fetchone()[0]
        for row in ("NEW", "OLD"):
            weighted = f"(SELECT min(5,p.priority+CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END) FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id={row}.request_id)"
            original = f"(SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id={row}.request_id)"
            sql = sql.replace(weighted, original)
        db.execute(f'DROP TRIGGER "{name}"')
        definitions.append(sql)
    db.execute("DROP TABLE standing_approvals")
    db.execute("DROP TABLE primary_objective")
    for sql in definitions:
        db.execute(sql)


class Service:
    """Run an isolated local service and clean it up even when a check fails."""

    def __init__(self, binary: Path = BINARY) -> None:
        self.binary = binary

    def __enter__(self) -> Service:
        if not self.binary.is_file():
            raise RuntimeError("Build Aviary first: cargo build --locked")
        self.directory = tempfile.TemporaryDirectory(prefix="aviary-smoke-")
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        self.address = f"127.0.0.1:{port}"
        self.process = subprocess.Popen(
            [
                str(self.binary),
                "serve",
                str(Path(self.directory.name) / "state.sqlite"),
                self.address,
            ],
            stderr=subprocess.DEVNULL,
        )
        try:
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                if self.process.poll() is not None:
                    raise RuntimeError("Test service exited before listening")
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=0.1):
                        return self
                except OSError:
                    time.sleep(0.02)
            raise TimeoutError("Test service did not start")
        except BaseException:
            self.close()
            raise

    def close(self) -> None:
        if self.process.poll() is None:
            self.process.kill()
        self.process.wait()
        self.directory.cleanup()

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        traceback: TracebackType | None,
    ) -> None:
        self.close()

    def run(self, operation: dict[str, Any]) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [str(BINARY), "call", self.address, json.dumps(operation)],
            text=True,
            capture_output=True,
            timeout=15,
            check=False,
        )

    def call(self, operation: dict[str, Any]) -> dict[str, Any]:
        result = self.run(operation)
        if result.returncode:
            raise RuntimeError(f"Aviary call failed: {result.stderr.strip()}")
        return json.loads(result.stdout)

    def join_all(self, *participants: str) -> None:
        for participant in participants:
            result = subprocess.run(
                [str(BINARY), "join-all", self.address, participant],
                text=True, capture_output=True, timeout=15, check=True,
            )
            assert json.loads(result.stdout) == {"channel": "all", "participant": participant}

    def wait_for(
        self, predicate: Callable[[], bool], description: str, timeout: float = 8
    ) -> None:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if predicate():
                return
            time.sleep(0.05)
        raise TimeoutError(f"Timed out waiting for {description}")


class Terminal:
    """Drive the real terminal client on a PTY and restore settings on failure."""

    def __init__(
        self,
        service: Service,
        *,
        cwd: Path | None = None,
        env: dict[str, str] | None = None,
        args: list[str] | None = None,
        columns: int = 80,
        rows: int = 24,
    ) -> None:
        self.service = service
        self.cwd = cwd
        self.env = env
        self.args = args or []
        self.columns = columns
        self.rows = rows

    def __enter__(self) -> Terminal:
        self.master, self.slave = pty.openpty()
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", self.rows, self.columns, 0, 0))
        self.settings = termios.tcgetattr(self.slave)
        self.screen = [[" "] * self.columns for _ in range(self.rows)]
        self.cursor = [0, 0]
        self.pending = ""
        self.awaiting_update = False
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
        try:
            self.process = subprocess.Popen(
                [str(BINARY), "tui", self.service.address, *self.args],
                stdin=self.slave,
                stdout=self.slave,
                stderr=self.slave,
                cwd=self.cwd,
                env=self.env,
            )
        except BaseException:
            os.close(self.master)
            os.close(self.slave)
            raise
        return self

    def send(self, text: str) -> None:
        self.awaiting_update = True
        os.write(self.master, text.encode())

    def _feed_screen(self, chunk: bytes) -> None:
        self.pending += self.decoder.decode(chunk)
        while self.pending:
            if self.pending.startswith("\x1b["):
                match = re.match(r"\x1b\[([0-9;?]*)([ -/]*)([@-~])", self.pending)
                if not match:
                    break
                args, _intermediate, command = match.groups()
                self.pending = self.pending[match.end():]
                if command in ("H", "f"):
                    parts = args.split(";")
                    self.cursor = [int(parts[0] or 1) - 1, int(parts[1] or 1) - 1 if len(parts) > 1 else 0]
                elif command == "J" and args == "2":
                    self.screen = [[" "] * self.columns for _ in range(self.rows)]
                continue
            char, self.pending = self.pending[0], self.pending[1:]
            row, col = self.cursor
            if char == "\r":
                self.cursor[1] = 0
            elif char == "\n":
                self.cursor[0] += 1
            elif ord(char) >= 32:
                width = 0 if unicodedata.combining(char) else (2 if unicodedata.east_asian_width(char) in ("W", "F") else 1)
                if width == 0:
                    if 0 <= row < self.rows and 0 < col <= self.columns:
                        self.screen[row][col - 1] += char
                    continue
                if 0 <= row < self.rows and 0 <= col < self.columns:
                    self.screen[row][col] = char
                    if width == 2 and col + 1 < self.columns:
                        self.screen[row][col + 1] = ""
                self.cursor[1] += width

    def expect(self, marker: str, timeout: float = 8) -> bytes:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.process.poll() is not None:
                raise AssertionError("Terminal exited early")
            screen = "\n".join("".join(row).rstrip() for row in self.screen).encode()
            if marker.encode() in b" ".join(screen.split()) and not self.awaiting_update:
                return screen
            if select.select([self.master], [], [], 0.2)[0]:
                self._feed_screen(os.read(self.master, 65536))
                self.awaiting_update = False
        screen = "\n".join("".join(row).rstrip() for row in self.screen).encode()
        raise AssertionError(f"Missing {marker!r} on terminal screen: {screen!r}")

    def quit(self) -> None:
        self.send("q")
        code = self.process.wait(timeout=5)
        if code != 0:
            raise AssertionError(f"Terminal exited with status {code}")
        if termios.tcgetattr(self.slave) != self.settings:
            raise AssertionError("Terminal settings were not restored")

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        traceback: TracebackType | None,
    ) -> None:
        try:
            if self.process.poll() is None:
                self.process.kill()
            self.process.wait()
            termios.tcsetattr(self.slave, termios.TCSANOW, self.settings)
        finally:
            os.close(self.master)
            os.close(self.slave)
