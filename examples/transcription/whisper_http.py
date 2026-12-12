#!/usr/bin/env python3
"""Record a short WAV with ALSA and send it to a configured transcription endpoint."""
import json
import os
import secrets
import signal
import subprocess
import sys
import urllib.error
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def stop_recorder_with_parent(parent_pid):
    """Ask Linux to kill the recorder if this adapter exits unexpectedly."""
    import ctypes
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(1, signal.SIGKILL, 0, 0, 0) != 0:  # PR_SET_PDEATHSIG
        os._exit(127)
    if os.getppid() != parent_pid:
        os._exit(127)


def main():
    endpoint = os.environ.get("AVIARY_TRANSCRIPTION_URL", "")
    model = os.environ.get("AVIARY_TRANSCRIPTION_MODEL", "")
    if not endpoint.startswith(("https://", "http://")) or not model or "\r" in model or "\n" in model:
        raise ValueError("set AVIARY_TRANSCRIPTION_URL and AVIARY_TRANSCRIPTION_MODEL")
    duration = int(os.environ.get("AVIARY_TRANSCRIPTION_SECONDS", "5"))
    if not 1 <= duration <= 60:
        raise ValueError("AVIARY_TRANSCRIPTION_SECONDS must be between 1 and 60")
    print(f"Recording for {duration} seconds...", file=sys.stderr, flush=True)
    parent_pid = os.getpid()
    recording = subprocess.run(
        ["arecord", "-q", "-t", "wav", "-f", "S16_LE", "-r", "16000", "-c", "1", "-d", str(duration)],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, check=True, timeout=duration + 15,
        preexec_fn=lambda: stop_recorder_with_parent(parent_pid),
    ).stdout
    if not recording or len(recording) > 4_000_000:
        raise ValueError("recording is empty or too large")
    boundary = "aviary-" + secrets.token_hex(16)
    body = (f'--{boundary}\r\nContent-Disposition: form-data; name="model"\r\n\r\n{model}\r\n'
            f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="audio.wav"\r\n'
            'Content-Type: audio/wav\r\n\r\n').encode() + recording + f'\r\n--{boundary}--\r\n'.encode()
    headers = {"Content-Type": f"multipart/form-data; boundary={boundary}"}
    key = os.environ.get("AVIARY_TRANSCRIPTION_API_KEY")
    if key:
        headers["Authorization"] = "Bearer " + key
    request = urllib.request.Request(endpoint, data=body, headers=headers, method="POST")
    print("Transcribing...", file=sys.stderr, flush=True)
    with urllib.request.build_opener(NoRedirect).open(request, timeout=60) as response:
        data = response.read(1_048_577)
    if len(data) > 1_048_576:
        raise ValueError("transcription response too large")
    payload = json.loads(data)
    text = payload.get("text") if isinstance(payload, dict) else None
    if not isinstance(text, str):
        raise ValueError("transcription response has no text")
    sys.stdout.write(text)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError, urllib.error.URLError) as error:
        print(f"Transcription failed: {type(error).__name__}", file=sys.stderr)
        sys.exit(1)
