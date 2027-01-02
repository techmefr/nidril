"""Client of the Nidril operator API, version @VERSION@, made from its description.

Nothing here opens a door: the folder holds the key of an operator, as
"nidril-fleet operator-keys" makes it. Python 3.9 or later, and no other package.
"""

import http.client
import json
import socket
import ssl
import tempfile
from pathlib import Path


class Refused(Exception):
    """The controller said no: its status, and its reason in a word."""

    def __init__(self, status, error):
        super().__init__(f"{status} {error}")
        self.status = status
        self.error = error


class _Connection(http.client.HTTPSConnection):
    def connect(self):
        raw = socket.create_connection((self.host, self.port), self.timeout)
        self.sock = self._context.wrap_socket(raw, server_hostname="@NAME@")


def _context(folder):
    folder = Path(folder)
    authority = (folder / "ca.crt").read_bytes()
    context = ssl.create_default_context(cadata=authority)
    certificate = ssl.DER_cert_to_PEM_cert((folder / "operator.crt").read_bytes())
    key = ssl.DER_cert_to_PEM_cert((folder / "operator.key").read_bytes())
    # Read from a file alone, which only this account can open and which goes at once.
    with tempfile.NamedTemporaryFile("w", suffix=".pem") as both:
        both.write(certificate + key.replace("CERTIFICATE", "PRIVATE KEY"))
        both.flush()
        context.load_cert_chain(both.name)
    return context


class Nidril:
    """One method for each call. What is left out is not sent."""

    def __init__(self, folder, address, timeout=30):
        host, _, port = address.rpartition(":")
        self._place = (host.strip("[]"), int(port))
        self._context = _context(folder)
        self._timeout = timeout

    def _call(self, name, body):
        sent = json.dumps({key: value for key, value in body.items() if value is not None})
        line = _Connection(*self._place, timeout=self._timeout, context=self._context)
        try:
            line.request("POST", f"/api/{name}", sent, {"content-type": "application/json"})
            answer = line.getresponse()
            said = json.loads(answer.read() or b"null")
        finally:
            line.close()
        if answer.status != 200:
            raise Refused(answer.status, said.get("error") if isinstance(said, dict) else None)
        return said
