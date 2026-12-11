#!/usr/bin/env python3
"""Check that supplied marker and control-like content cannot change TUI styles."""
import re
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Service

SGR = re.compile(r"\x1b\[([0-9;]*)m")


def styled_characters(line):
    """Decode tmux's SGR attributes for each printable character on one row."""
    def default_style():
        return {"fg": None, "bg": None, "bold": False, "dim": False,
                "italic": False, "underline": False, "reverse": False}

    style = default_style()
    result = []
    offset = 0
    for match in SGR.finditer(line):
        result.extend((char, tuple(style.items())) for char in line[offset:match.start()])
        codes = [int(code) if code else 0 for code in match.group(1).split(";")]
        index = 0
        while index < len(codes):
            code = codes[index]
            if code == 0:
                style = default_style()
            elif code == 1:
                style["bold"] = True
            elif code == 2:
                style["dim"] = True
            elif code == 22:
                style["bold"] = style["dim"] = False
            elif code in (3, 23):
                style["italic"] = code == 3
            elif code in (4, 24):
                style["underline"] = code == 4
            elif code in (7, 27):
                style["reverse"] = code == 7
            elif code in (39, 49):
                style["fg" if code == 39 else "bg"] = None
            elif 30 <= code <= 37 or 90 <= code <= 97:
                style["fg"] = code
            elif 40 <= code <= 47 or 100 <= code <= 107:
                style["bg"] = code
            elif code in (38, 48) and index + 1 < len(codes):
                length = 3 if codes[index + 1] == 5 else 5 if codes[index + 1] == 2 else 0
                assert length and index + length <= len(codes), line
                style["fg" if code == 38 else "bg"] = tuple(codes[index:index + length])
                index += length - 1
            else:
                raise AssertionError(f"unsupported SGR {code} in {line!r}")
            index += 1
        offset = match.end()
    result.extend((char, tuple(style.items())) for char in line[offset:])
    return result


def main():
    with Service() as service, tempfile.TemporaryDirectory(prefix="aviary-literal-style-") as directory:
        decision = service.call({"op": "submit", "request": {"identity": "literal-style", "agent": "worker",
            "question": "Literal style check", "explanation": "BASELINE\n> MARKER\n\x1b[1;4;31m INJECTION\nAFTER",
            "options": ["Continue"]}})["id"]
        for width, height in ((100, 24), (40, 12)):
            socket = str(Path(directory) / f"{width}.sock")

            def tmux(*args, check=True):
                return subprocess.run(["tmux", "-f", "/dev/null", "-S", socket, *args],
                                      text=True, capture_output=True, timeout=5, check=check)

            def capture():
                return tmux("capture-pane", "-e", "-p", "-t", "aviary:").stdout.splitlines()

            try:
                tmux("new-session", "-d", "-s", "aviary", "-x", str(width), "-y", str(height),
                     str(BINARY), "tui", service.address)
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    if "Literal style check" in "\n".join(capture()):
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError("decision did not load")
                for _ in range(20):
                    tmux("send-keys", "-t", "aviary:", "PageUp")
                styles = {}
                for _ in range(30):
                    for raw in capture():
                        cells = styled_characters(raw)
                        text = "".join(char for char, _ in cells)
                        for marker in ("BASELINE", "> MARKER", "[1;4;31m INJECTION", "AFTER"):
                            position = text.find(marker)
                            if position >= 0:
                                styles[marker] = {style for _, style in cells[position:position + len(marker)]}
                    if len(styles) == 4:
                        break
                    tmux("send-keys", "-t", "aviary:", "PageDown")
                    time.sleep(0.08)
                assert len(styles) == 4, (width, styles, capture())
                assert len(styles["BASELINE"]) == 1, (width, styles)
                assert all(style == styles["BASELINE"] for style in styles.values()), (width, styles)
                assert service.call({"op": "get", "id": decision})["answer"] is None
                tmux("send-keys", "-t", "aviary:", "q")
            finally:
                tmux("kill-server", check=False)
    print("Literal marker and escape-like content preserved terminal styles at both widths")


if __name__ == "__main__":
    main()
