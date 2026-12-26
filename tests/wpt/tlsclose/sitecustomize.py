"""Only loaded by the isolated WPT fixture server.

Python's ThreadingHTTPServer uses plain TCP shutdown for accepted sockets,
including TLS connections with a close-delimited response body. Finish TLS
before TCP shutdown. This keeps client-side truncation checks intact. No
test, HTTP response, assertion or expectation is modified.
"""
import socketserver
import ssl

original_shutdown = socketserver.TCPServer.shutdown_request


def shutdown(self, stream):
    if isinstance(stream, ssl.SSLSocket):
        try:
            stream.settimeout(0.3)
            stream.unwrap()
        except (ValueError, OSError):
            pass
    return original_shutdown(self, stream)


socketserver.TCPServer.shutdown_request = shutdown
