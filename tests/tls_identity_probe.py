#!/usr/bin/env python3
"""Test the isolated TLS identity experiment with disposable certificates."""
import hashlib
import json
import ssl
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "examples"))
from tls_identity_probe import MemoryConnection, Principal, authorize_sender, bind_principal, contexts, read_message


def command(*args):
    subprocess.run(["openssl", *map(str, args)], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)


def ca(directory, name):
    key, cert = directory / f"{name}.key", directory / f"{name}.pem"
    command("req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-keyout", key, "-out", cert, "-subj", f"/CN={name}", "-days", "1", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign")
    return key, cert


def leaf(directory, name, authority, serial, server=False):
    ca_key, ca_cert = authority
    key, request, cert, ext = (directory / f"{name}.{suffix}" for suffix in ("key", "csr", "pem", "ext"))
    ext.write_text("basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=" + ("serverAuth\nsubjectAltName=DNS:service.test\n" if server else "clientAuth\n"))
    command("req", "-new", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-keyout", key, "-out", request, "-subj", f"/CN={name}")
    command("x509", "-req", "-in", request, "-CA", ca_cert, "-CAkey", ca_key, "-set_serial", str(serial), "-out", cert, "-days", "1", "-extfile", ext)
    return key, cert


def rejected(action, errors):
    try:
        action()
    except errors:
        return
    raise AssertionError("expected rejection")


def main():
    with tempfile.TemporaryDirectory(prefix="aviary-tls-probe-") as temp:
        directory = Path(temp)
        trusted = ca(directory, "trusted")
        other = ca(directory, "other")
        server_key, server_cert = leaf(directory, "service", trusted, 1, server=True)
        alice_key, alice_cert = leaf(directory, "alice", trusted, 2)
        bob_key, bob_cert = leaf(directory, "bob", trusted, 3)
        bad_key, bad_cert = leaf(directory, "bad", other, 4)
        bad_server_key, bad_server_cert = leaf(directory, "bad-service", other, 5, server=True)
        digest = lambda cert: hashlib.sha256(ssl.PEM_cert_to_DER_cert(cert.read_text())).digest()
        allowed = {digest(alice_cert): Principal("workspace-a", "alice"), digest(bob_cert): Principal("workspace-b", "bob")}

        def connection(cert=None, key=None, name="service.test"):
            server, client = contexts(server_cert, server_key, trusted[1], cert, key)
            return MemoryConnection(server, client, name)

        alice = connection(alice_cert, alice_key)
        rejected(lambda: bind_principal(alice, allowed), (ValueError, PermissionError))
        alice.handshake()
        assert alice.client.version() == "TLSv1.3" and alice.server.version() == "TLSv1.3"
        principal = bind_principal(alice, allowed)
        assert principal == Principal("workspace-a", "alice")
        request = json.loads(alice.send_client(b'{"sender":"alice","body":"hello"}'))
        assert authorize_sender(principal, request) == ("workspace-a", "alice")
        assert alice.send_server(b'{"event":"change"}') == b'{"event":"change"}'
        rejected(lambda: authorize_sender(principal, {"sender": "bob"}), (PermissionError,))
        rejected(lambda: authorize_sender(principal, {"sender": "alice", "workspace": "workspace-b"}), (PermissionError,))
        rejected(lambda: bind_principal(alice, {}), (PermissionError,))

        bob = connection(bob_cert, bob_key)
        bob.handshake()
        bob_principal = bind_principal(bob, allowed)
        rejected(lambda: bind_principal(bob, {digest(alice_cert): allowed[digest(alice_cert)]}), (PermissionError,))
        assert bob_principal == Principal("workspace-b", "bob")
        records = {("workspace-a", 7): {"audience": ("alice",), "body": "A private"},
                   ("workspace-b", 7): {"audience": ("bob",), "body": "B private"},
                   ("workspace-a", 8): {"audience": ("someone-else",), "body": "not Alice's"}}
        assert read_message(principal, records, 7) == "A private"
        assert read_message(bob_principal, records, 7) == "B private"
        rejected(lambda: read_message(principal, records, 8), (PermissionError,))
        rejected(lambda: read_message(bob_principal, records, 8), (PermissionError,))
        rejected(lambda: connection().handshake(), (ssl.SSLError,))
        rejected(lambda: connection(bad_cert, bad_key).handshake(), (ssl.SSLError,))
        rejected(lambda: connection(alice_cert, alice_key, "wrong.test").handshake(), (ssl.SSLError,))
        bad_server, client = contexts(bad_server_cert, bad_server_key, trusted[1], alice_cert, alice_key)
        rejected(lambda: MemoryConnection(bad_server, client, "service.test").handshake(), (ssl.SSLError,))

        tampered = connection(alice_cert, alice_key)
        tampered.handshake()
        plaintext = b"distinct secret payload for integrity check"
        assert tampered.client.write(plaintext) == len(plaintext)
        wire = bytearray(tampered.client_out.read())
        assert plaintext not in wire and len(wire) > len(plaintext)
        wire[-1] ^= 1
        tampered.server_in.write(wire)
        rejected(lambda: tampered.server.read(len(plaintext)), (ssl.SSLError,))
    print("In-memory TLS identity experiment passed")


if __name__ == "__main__":
    main()
