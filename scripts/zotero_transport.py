"""HTTPS transport for the Zotero API and its attachment storage."""
import os
from http.client import HTTPSConnection
from urllib.error import URLError
from urllib.parse import urlsplit
from urllib.request import HTTPSHandler, HTTPRedirectHandler, ProxyHandler, build_opener, urlopen


class ProxyConfigurationError(ValueError):
    """A configuration error safe to report without printing the proxy URL."""


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class HTTPSOnlyRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if urlsplit(newurl).scheme != "https":
            fp.close()
            raise URLError("SOCKS Zotero transport requires HTTPS")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


class SocksHTTPSHandler(HTTPSHandler):
    def __init__(self, host, port):
        super().__init__()
        try:
            import socks
        except ModuleNotFoundError as error:
            raise ProxyConfigurationError(
                "SOCKS maintenance requires PySocks in the worker's Python environment. "
                "Install requirements-socks.txt."
            ) from error
        self.socks = socks
        self.endpoint = host, port

    def connect(self, address, timeout, source_address):
        try:
            return self.socks.create_connection(
                address, timeout=timeout, source_address=source_address,
                proxy_type=self.socks.SOCKS5, proxy_addr=self.endpoint[0],
                proxy_port=self.endpoint[1], proxy_rdns=True,
            )
        except (self.socks.ProxyConnectionError, self.socks.GeneralProxyError) as error:
            if error.socket_err is not None:
                raise error.socket_err from error
            raise

    def https_open(self, request):
        def connection(host, **kwargs):
            conn = HTTPSConnection(host, **kwargs)
            # Keep urllib's TLS context and the destination hostname for SNI and certificate checks.
            conn._create_connection = self.connect
            return conn

        return self.do_open(connection, request, context=self._context)


class Transport:
    def __init__(self):
        proxy = os.getenv("MNEMOSYNE_PROXY", "")
        self.handlers = ()
        self.socks = False
        if not proxy.strip():
            return
        try:
            endpoint = urlsplit(proxy)
            if (endpoint.scheme not in {"http", "socks5", "socks5h"}
                    or not endpoint.hostname or not endpoint.port or endpoint.username is not None
                    or endpoint.password is not None or endpoint.path or "?" in proxy or "#" in proxy):
                raise ValueError
        except ValueError as error:
            raise ProxyConfigurationError("Invalid MNEMOSYNE_PROXY. Use a scheme, host and port.") from error
        if endpoint.scheme == "http":
            self.handlers = (ProxyHandler({"https": proxy}),)
        else:
            self.socks = True
            self.handlers = (ProxyHandler({}), SocksHTTPSHandler(endpoint.hostname, endpoint.port))

    def open(self, request, *, timeout, follow_redirects=True):
        if self.socks and request.type != "https":
            raise URLError("SOCKS Zotero transport requires HTTPS")
        handlers = self.handlers
        if not follow_redirects:
            handlers = (*handlers, NoRedirect())
        elif self.socks:
            handlers = (*handlers, HTTPSOnlyRedirect())
        if not handlers:
            return urlopen(request, timeout=timeout)
        return build_opener(*handlers).open(request, timeout=timeout)
