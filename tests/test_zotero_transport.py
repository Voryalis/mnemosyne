import contextlib
import http.server
import json
import os
from pathlib import Path
import select
import shutil
import socket
import socketserver
import ssl
import struct
import subprocess
import tempfile
import threading
import unittest
from unittest.mock import patch
from urllib.error import HTTPError, URLError

from scripts import zotero_ai_evidence as evidence
from scripts import zotero_maintenance as maintenance
from scripts import zotero_mcp as mcp
from scripts import zotero_transport as transport


class Tunnel(socketserver.StreamRequestHandler):
    def handle(self):
        # Record the destination the client supplied and map it to the loopback
        # TLS fixture. No connection leaves the test machine.
        preface = self.rfile.peek(1)
        if not preface:
            return
        if preface[0] == 5:
            version, count = self.rfile.read(2)
            if version != 5 or 0 not in self.rfile.read(count):
                raise ValueError("Expected SOCKS5 without proxy credentials")
            self.wfile.write(b"\x05\x00")
            if self.rfile.read(4) != b"\x05\x01\x00\x03":
                raise ValueError("Expected SOCKS5 CONNECT with a domain name")
            size = self.rfile.read(1)[0]
            host = self.rfile.read(size).decode("ascii")
            port, = struct.unpack("!H", self.rfile.read(2))
            acknowledge = b"\x05\x00\x00\x01\x7f\x00\x00\x01\x00\x00"
        else:
            method, address, _ = self.rfile.readline().decode().strip().split(" ")
            if method != "CONNECT":
                raise ValueError("Expected HTTP CONNECT")
            host, port = address.rsplit(":", 1)
            port = int(port)
            while line := self.rfile.readline():
                if line == b"\r\n":
                    break
            if not line:
                return
            acknowledge = b"HTTP/1.1 200 Connection established\r\n\r\n"
        self.server.destinations.append((host, port))
        with socket.create_connection(self.server.destination, timeout=3) as upstream:
            self.wfile.write(acknowledge)
            while True:
                ready, _, _ = select.select([self.connection, upstream], [], [], 4)
                if not ready:
                    return
                for source in ready:
                    try:
                        data = source.recv(16384)
                        if not data:
                            return
                        target = upstream if source is self.connection else self.connection
                        target.sendall(data)
                    except (ConnectionResetError, BrokenPipeError):
                        return


class ZoteroFixture(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.requests.append(("GET", self.headers["Host"], self.path, self.headers["Zotero-API-Key"]))
        if self.path in self.server.pages:
            body, headers = self.server.pages[self.path]
            self.send_response(200)
            for name, value in headers.items():
                self.send_header(name, value)
            self.end_headers()
            self.wfile.write(body)
        elif self.path.endswith("/file"):
            self.send_response(302)
            self.send_header("Location", "https://storage.zotero.org/download")
            self.end_headers()
        elif "/downgrade-" in self.path:
            scheme = self.path.rsplit("-", 1)[-1]
            self.send_response(302)
            self.send_header("Location", f"{scheme}://storage.zotero.org/download")
            self.end_headers()
        elif self.path.endswith("/throttled") and not self.server.throttled:
            self.server.throttled = True
            self.send_response(429)
            self.send_header("Retry-After", "2")
            self.end_headers()
        else:
            self.respond(200, b"fixture")

    def do_POST(self):
        self.server.requests.append(("POST", self.headers["Host"], self.path, self.headers["Zotero-API-Key"]))
        body = self.rfile.read(int(self.headers["Content-Length"]))
        self.server.uploads.append(body)
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "https://storage.zotero.org/download")
            self.end_headers()
        else:
            self.respond(201, b"")

    def respond(self, status, body):
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


@contextlib.contextmanager
def running(server):
    with server:
        thread = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.02}, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


@unittest.skipUnless(shutil.which("openssl"), "Requires OpenSSL to generate a temporary TLS certificate")
class ProxyIntegrationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.temp.cleanup)
        cls.cert = Path(cls.temp.name) / "cert.pem"
        key = Path(cls.temp.name) / "key.pem"
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                        "-subj", "/CN=api.zotero.org",
                        "-addext", "subjectAltName=DNS:api.zotero.org,DNS:storage.zotero.org,DNS:localhost",
                        "-keyout", str(key), "-out", str(cls.cert)],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        cls.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        cls.tls.load_cert_chain(cls.cert, key)

    @contextlib.contextmanager
    def fixture(self):
        httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), ZoteroFixture)
        httpd.socket = self.tls.wrap_socket(httpd.socket, server_side=True)
        httpd.requests, httpd.uploads = [], []
        httpd.throttled = False
        httpd.pages = {}
        proxy = socketserver.ThreadingTCPServer(("127.0.0.1", 0), Tunnel)
        proxy.destination = httpd.server_address
        proxy.destinations = []
        with running(httpd), running(proxy):
            yield httpd, proxy

    def test_socks_aliases_resolve_at_proxy_for_api_download_and_evidence_upload(self):
        try:
            import socks  # noqa: F401
        except ImportError:
            self.skipTest("Install requirements-socks.txt")
        original_resolver = socket.getaddrinfo

        def no_destination_dns(host, *args, **kwargs):
            self.assertEqual("127.0.0.1", host)
            return original_resolver(host, *args, **kwargs)

        for scheme in ("socks5", "socks5h"):
            with self.subTest(scheme=scheme), self.fixture() as (origin, proxy), patch.dict(
                os.environ, {"MNEMOSYNE_PROXY": f"{scheme}://127.0.0.1:{proxy.server_address[1]}",
                             "SSL_CERT_FILE": str(self.cert), "no_proxy": "*",
                             "https_proxy": "http://127.0.0.1:1"}, clear=True
            ), patch.object(socket, "getaddrinfo", side_effect=no_destination_dns):
                api = maintenance.Zotero(42, "synthetic-key", max_retries=0)
                self.assertEqual(b"fixture", api.request("/file", raw_response=True))
                evidence.storage_post("https://storage.zotero.org/upload", "text/plain", b"fixture", 3, api.transport)
                self.assertEqual([("api.zotero.org", 443), ("storage.zotero.org", 443),
                                  ("storage.zotero.org", 443)], proxy.destinations)
                self.assertEqual(["synthetic-key", None, None], [record[3] for record in origin.requests])
                self.assertEqual([b"fixture"], origin.uploads)
                with self.assertRaises(HTTPError) as blocked_upload:
                    evidence.storage_post("https://storage.zotero.org/redirect", "text/plain",
                                          b"fixture", 3, api.transport)
                self.assertEqual(302, blocked_upload.exception.code)
                blocked_upload.exception.close()
                self.assertEqual("POST", origin.requests[-1][0])
                for downgrade in ("http", "ftp"):
                    with self.assertRaisesRegex(URLError, "requires HTTPS"):
                        api.request(f"/downgrade-{downgrade}", raw_response=True)
                self.assertEqual(6, len(proxy.destinations))
                api.base = "https://wrong.zotero.org"
                with self.assertRaises(URLError) as wrong_host:
                    api.request("/items")
                self.assertIsInstance(wrong_host.exception.reason, ssl.SSLCertVerificationError)

    def test_socks_honors_backoff_and_negotiation_timeout(self):
        try:
            import socks  # noqa: F401
        except ImportError:
            self.skipTest("Install requirements-socks.txt")
        with self.fixture() as (origin, proxy), patch.dict(
            os.environ, {"MNEMOSYNE_PROXY": f"socks5h://127.0.0.1:{proxy.server_address[1]}",
                         "SSL_CERT_FILE": str(self.cert)}, clear=True
        ), patch.object(maintenance.time, "sleep") as sleep:
            api = maintenance.Zotero(42, "synthetic-key", max_retries=1)
            self.assertEqual(b"fixture", api.request("/throttled", raw_response=True))
            self.assertEqual(2, len(origin.requests))
            sleep.assert_called_once()
            self.assertGreater(sleep.call_args.args[0], 1)

        release = threading.Event()

        class SilentProxy(socketserver.BaseRequestHandler):
            def handle(self):
                release.wait(timeout=3)

        with running(socketserver.ThreadingTCPServer(("127.0.0.1", 0), SilentProxy)) as proxy, patch.dict(
            os.environ, {"MNEMOSYNE_PROXY": f"socks5h://127.0.0.1:{proxy.server_address[1]}"}, clear=True
        ):
            try:
                api = maintenance.Zotero(42, "synthetic-key", timeout=0.1, max_retries=0)
                with self.assertRaises(URLError) as timeout:
                    api.request("/items")
                self.assertIsInstance(timeout.exception.reason, TimeoutError)
            finally:
                release.set()

    def test_cleanup_reads_paginated_api_data_through_socks_and_reports_bad_headers(self):
        try:
            import socks  # noqa: F401
        except ImportError:
            self.skipTest("Install requirements-socks.txt")
        with self.fixture() as (origin, proxy), tempfile.TemporaryDirectory() as state, patch.dict(
            os.environ, {"MNEMOSYNE_PROXY": f"socks5h://127.0.0.1:{proxy.server_address[1]}",
                         "SSL_CERT_FILE": str(self.cert)}, clear=True
        ):
            request = {"operation": "plan_child_note_cleanup", "library": "/groups/42",
                       "args": {"library": "group:42"}, "state": state, "allowWrite": False}
            prefix = "/groups/42/items?includeTrashed=1&limit=100&start="
            parent = {"data": {"key": "PARENT01", "itemType": "book", "version": 1}}
            child = {"key": "CHILD001", "itemType": "note", "version": 2, "parentItem": "PARENT01", "note": "fixture"}
            rows = [{"data": child}, {"data": child | {"key": "CHILD002"}}]
            headers = {"Total-Results": "3", "Last-Modified-Version": "2"}
            origin.pages = {
                prefix + "0": (json.dumps([parent]).encode(), headers),
                prefix + "1": (json.dumps(rows).encode(), headers),
                "/groups/42/collections?limit=100&start=0": (b"[]", {"Total-Results": "0"}),
            }
            plan = mcp.run(request, "synthetic-key")
            self.assertEqual(["CHILD002"], plan["groups"][0]["trash"])
            self.assertEqual(["GET"] * 3, [record[0] for record in origin.requests])
            self.assertEqual([("api.zotero.org", 443)] * 3, proxy.destinations)

            origin.pages[prefix + "1"] = (json.dumps(rows).encode(), {"Total-Results": "3"})
            with self.assertRaises(mcp.PhaseFailure) as failed:
                mcp.run(request, "synthetic-key")
            report = mcp.diagnostic(failed.exception)
            self.assertEqual({"phase": "scan_items", "code": "pagination_headers"}, report["diagnostic"])
            self.assertIn("page start 1", report["error"])
            self.assertNotIn("CHILD", report["error"])
            self.assertNotIn("synthetic-key", report["error"])

    def test_http_connect_and_direct_connections_work_without_socks_dependency(self):
        with self.fixture() as (origin, proxy), patch.dict(os.environ, {"SSL_CERT_FILE": str(self.cert)}, clear=True), patch.dict(
            "sys.modules", {"socks": None}
        ):
            api = maintenance.Zotero(42, "synthetic-key", max_retries=0)
            api.base = f"https://localhost:{origin.server_port}"
            self.assertEqual(b"fixture", api.request("/items", raw_response=True))
            self.assertEqual([], proxy.destinations)
            with patch.dict(os.environ, {"MNEMOSYNE_PROXY": f"http://127.0.0.1:{proxy.server_address[1]}"}):
                api = maintenance.Zotero(42, "synthetic-key", max_retries=0)
                self.assertEqual(b"fixture", api.request("/file", raw_response=True))
                evidence.storage_post("https://storage.zotero.org/upload", "text/plain", b"http", 3, api.transport)
            self.assertEqual([("api.zotero.org", 443), ("storage.zotero.org", 443),
                              ("storage.zotero.org", 443)], proxy.destinations)
            self.assertEqual(["synthetic-key", "synthetic-key", None, None],
                             [record[3] for record in origin.requests])


class ProxyConfigurationTests(unittest.TestCase):
    def test_missing_dependency_fails_closed_with_installation_hint(self):
        with patch.dict("sys.modules", {"socks": None}), patch.dict(
            os.environ, {"MNEMOSYNE_PROXY": "socks5h://localhost:1080"}
        ), patch.object(transport, "urlopen") as direct:
            with self.assertRaisesRegex(transport.ProxyConfigurationError, "requirements-socks.txt"):
                maintenance.Zotero(42, "synthetic-key")
            direct.assert_not_called()

    def test_invalid_proxy_is_rejected_without_echoing_credentials(self):
        with patch.dict(os.environ, {"MNEMOSYNE_PROXY": "socks5://user:password@localhost:1080"}):
            with self.assertRaisesRegex(transport.ProxyConfigurationError, "^Invalid MNEMOSYNE_PROXY\\."):
                transport.Transport()
