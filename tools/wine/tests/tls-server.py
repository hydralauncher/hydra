"""HTTPS on 127.0.0.1 and ::1, one port for each certificate. Usage: tls-server.py <file for the ports> <name>.pem..."""
import http.server, os, socket, ssl, sys, threading


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Length", "6")
        self.end_headers()
        self.wfile.write(b"hello\n")

    def log_message(self, *args):
        pass


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, family, port, context):
        self.address_family, self.context = family, context
        super().__init__(("::1" if family == socket.AF_INET6 else "127.0.0.1", port), Page)

    def finish_request(self, request, address):  # in the thread of the connection, so that nobody has to wait for it
        request.settimeout(20)
        with self.context.wrap_socket(request, server_side=True) as connection:
            super().finish_request(connection, address)

    def handle_error(self, request, address):  # a client that refuses the certificate just leaves
        pass


def serve(pem):
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(pem)
    for _ in range(20):
        first = Server(socket.AF_INET, 0, context)
        try:
            second = Server(socket.AF_INET6, first.server_port, context)
        except OSError:
            first.server_close()
            continue
        for server in first, second:
            threading.Thread(target=server.serve_forever, daemon=True).start()
        return first.server_port
    sys.exit("no free port")


ports = [str(serve(pem)) for pem in sys.argv[2:]]
with open(sys.argv[1] + ".part", "w") as file:
    file.write(" ".join(ports))
os.rename(sys.argv[1] + ".part", sys.argv[1])
threading.Event().wait()
