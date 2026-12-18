#!/usr/bin/env python3
"""In-memory TLS identity experiment. This is not an Aviary security boundary.

No sockets or application database are used. A successful result does not
establish gateway isolation, production certificate management or V3 security.
"""
import hashlib
import ssl
from dataclasses import dataclass


@dataclass(frozen=True)
class Principal:
    workspace: str
    participant: str


def contexts(server_cert, server_key, ca_cert, client_cert=None, client_key=None):
    """Make TLS 1.3 contexts with mandatory server and client certificates."""
    server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    server.minimum_version = server.maximum_version = ssl.TLSVersion.TLSv1_3
    server.verify_mode = ssl.CERT_REQUIRED
    server.load_cert_chain(server_cert, server_key)
    server.load_verify_locations(cafile=ca_cert)
    server.num_tickets = 0
    client = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    client.minimum_version = client.maximum_version = ssl.TLSVersion.TLSv1_3
    client.load_verify_locations(cafile=ca_cert)
    if client_cert is not None:
        if client_key is None:
            raise ValueError("client key required with certificate")
        client.load_cert_chain(client_cert, client_key)
    elif client_key is not None:
        raise ValueError("client certificate required with key")
    return server, client


class MemoryConnection:
    """Two TLS endpoints connected only by memory BIOs."""
    def __init__(self, server_context, client_context, server_name):
        self.server_in, self.server_out = ssl.MemoryBIO(), ssl.MemoryBIO()
        self.client_in, self.client_out = ssl.MemoryBIO(), ssl.MemoryBIO()
        self.server = server_context.wrap_bio(self.server_in, self.server_out, server_side=True)
        self.client = client_context.wrap_bio(self.client_in, self.client_out, server_hostname=server_name)

    def pump(self):
        self.server_in.write(self.client_out.read())
        self.client_in.write(self.server_out.read())

    def handshake(self):
        complete = [False, False]
        for _ in range(64):
            for index, endpoint in enumerate((self.client, self.server)):
                if complete[index]:
                    continue
                try:
                    endpoint.do_handshake()
                    complete[index] = True
                except ssl.SSLWantReadError:
                    pass
                self.pump()
            if all(complete):
                return
        raise TimeoutError("TLS handshake did not complete")

    def send_client(self, payload):
        written = self.client.write(payload)
        if written != len(payload):
            raise ValueError("partial application write")
        self.pump()
        return self.server.read(len(payload))

    def send_server(self, payload):
        written = self.server.write(payload)
        if written != len(payload):
            raise ValueError("partial application write")
        self.pump()
        return self.client.read(len(payload))


def bind_principal(connection, allowed):
    """Map the verified certificate to a configured identity, never to a label in data."""
    certificate = connection.server.getpeercert(binary_form=True)
    if not certificate:
        raise PermissionError("no verified client certificate")
    digest = hashlib.sha256(certificate).digest()
    principal = allowed.get(digest)
    if not isinstance(principal, Principal):
        raise PermissionError("certificate has no principal mapping")
    return principal


def authorize_sender(principal, message):
    """Illustrate binding: reject caller-selected workspace/principal and another sender."""
    if not isinstance(principal, Principal) or not isinstance(message, dict):
        raise PermissionError("missing connection identity")
    if "workspace" in message or "principal" in message:
        raise PermissionError("identity cannot be selected by the message")
    if message.get("sender") != principal.participant:
        raise PermissionError("sender is not assigned to this connection")
    return principal.workspace, principal.participant


def read_message(principal, records, message_id):
    """Illustrate workspace and recipient scoping on a caller-supplied ID."""
    if not isinstance(principal, Principal) or type(message_id) is not int or message_id <= 0:
        raise PermissionError("unavailable")
    record = records.get((principal.workspace, message_id))
    if (not isinstance(record, dict) or not isinstance(record.get("audience"), (list, tuple))
            or not all(isinstance(item, str) for item in record["audience"])
            or not isinstance(record.get("body"), str) or principal.participant not in record["audience"]):
        raise PermissionError("unavailable")
    return record["body"]
