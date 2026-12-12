#!/usr/bin/env python3
"""Exercise the reference adapter and terminal against a local fake service."""
import http.server
import os
import subprocess
import tempfile
import threading
from pathlib import Path
from support import ROOT, Service, Terminal


class Handler(http.server.BaseHTTPRequestHandler):
    requests = []
    fail = False

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        self.__class__.requests.append((self.path, self.headers, body))
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/stolen")
            self.end_headers()
            return
        if self.fail:
            self.send_response(503)
            self.end_headers()
            return
        response = b'{"text":" dictated"}'
        self.send_response(200)
        self.send_header("Content-Length", str(len(response)))
        self.end_headers()
        self.wfile.write(response)

    def log_message(self, format, *args):
        pass


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        with tempfile.TemporaryDirectory(prefix="aviary-speech-") as directory, Service() as service:
            recorder = Path(directory) / "arecord"
            recorder.write_text('#!/bin/sh\nprintf "RIFFtest-WAVE"\n')
            recorder.chmod(0o700)
            env = dict(os.environ, PATH=directory + os.pathsep + os.environ.get("PATH", ""),
                       AVIARY_TRANSCRIBER=str(ROOT / "examples/transcription/whisper_http.py"),
                       AVIARY_TRANSCRIPTION_URL=f"http://127.0.0.1:{server.server_port}/transcriptions",
                       AVIARY_TRANSCRIPTION_MODEL="test-model", AVIARY_TRANSCRIPTION_API_KEY="test-key",
                       AVIARY_TRANSCRIPTION_SECONDS="1")
            with Terminal(service, env=env) as terminal:
                terminal.expect("No decisions")
                terminal.send("m")
                terminal.expect("Compose instruction")
                terminal.send("Before")
                terminal.send("\x17")
                terminal.expect("Transcription inserted; review draft")
                terminal.expect("Before dictated")
                path, headers, body = Handler.requests[-1]
                assert path == "/transcriptions" and headers["Authorization"] == "Bearer test-key"
                assert b'name="model"\r\n\r\ntest-model' in body
                assert b'name="file"; filename="audio.wav"' in body and b"RIFFtest-WAVE" in body
                Handler.fail = True
                terminal.send("\x17")
                terminal.expect("Transcription did not update draft")
                terminal.expect("Before dictated")
                terminal.send("!")
                terminal.expect("Before dictated!")
                terminal.send("\x1b")
                terminal.expect("No decisions")
                terminal.quit()
            redirect_env = dict(env, AVIARY_TRANSCRIPTION_URL=f"http://127.0.0.1:{server.server_port}/redirect")
            count = len(Handler.requests)
            result = subprocess.run([env["AVIARY_TRANSCRIBER"]], env=redirect_env, capture_output=True, timeout=10)
            assert result.returncode != 0 and b"test-key" not in result.stderr
            assert [entry[0] for entry in Handler.requests[count:]] == ["/redirect"]
            Handler.fail = False
            decision = service.call({"op": "submit", "request": {"identity": "speech-http", "agent": "agent", "question": "Speech question", "options": []}})["id"]
            with Terminal(service, env=env) as terminal:
                terminal.expect("Speech question")
                terminal.send("j\r")
                terminal.expect("Custom answer")
                terminal.send("Answer")
                terminal.send("\x17")
                terminal.expect("Transcription inserted; review draft")
                terminal.expect("Answer dictated")
                assert service.call({"op": "get", "id": decision})["answer"] is None
                terminal.send("!\r")
                service.wait_for(lambda: service.call({"op": "get", "id": decision})["answer"] == {"type": "custom", "value": "Answer dictated!"}, "reviewed answer")
                terminal.quit()
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    print("HTTP transcription adapter, reviewed drafts and service failure passed")


if __name__ == "__main__":
    main()
