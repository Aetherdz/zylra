#!/usr/bin/env python3
"""Throwaway HTTP/1.1 benchmark server with Range support and knobs (dev-only).

Routes:
  /big              the big blob (default 1 GiB)
  /small/<index>    slice <index> of the small blob (256 KiB each by default)
  /__stats          JSON counters

Knobs:
  --per-conn-rate BPS   per-connection pacing (0 = unlimited)
  --total-cap BPS       global pacing across all connections
  --latency-ms MS       delay before response headers
  --reset-prob P        probability of closing a response midway (0..1)
  --ranges on|off|ignore
  --port N
"""
import argparse
import json
import os
import random
import socket
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SMALL_SIZE = 256 * 1024


class Tokens:
    """Global byte budget shaped as a continuous-rate bucket."""

    def __init__(self, rate_bps: int):
        self.rate = rate_bps
        self.lock = threading.Lock()
        self.allowance = 0.0
        self.last = time.monotonic()

    def consume(self, amount: int) -> None:
        if self.rate <= 0:
            return
        while True:
            with self.lock:
                now = time.monotonic()
                self.allowance += (now - self.last) * self.rate
                self.last = now
                if self.allowance > self.rate:
                    self.allowance = self.rate
                if self.allowance >= amount:
                    self.allowance -= amount
                    return
                deficit = amount - self.allowance
            time.sleep(deficit / self.rate)


class State:
    def __init__(self, args):
        self.args = args
        self.lock = threading.Lock()
        self.connections = 0
        self.requests = 0
        self.range_requests = 0
        self.bytes_sent = 0
        self.resets = 0
        self.tokens = Tokens(args.total_cap)
        self.big_fd = os.open(args.big, os.O_RDONLY)
        self.small_fd = os.open(args.small, os.O_RDONLY)
        self.big_size = os.fstat(self.big_fd).st_size


def parse_range(header, total):
    if not header or not header.startswith("bytes="):
        return None
    spec = header[len("bytes="):].strip()
    if "," in spec:
        spec = spec.split(",")[0]
    start_text, _, end_text = spec.partition("-")
    try:
        if start_text == "":
            suffix = int(end_text)
            start = max(0, total - suffix)
            end = total - 1
        else:
            start = int(start_text)
            end = int(end_text) if end_text else total - 1
    except ValueError:
        return None
    if start >= total:
        return "unsatisfiable"
    end = min(end, total - 1)
    if end < start:
        return None
    return (start, end)


def make_handler(state: State):
    args = state.args

    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"
        counted = False

        def setup(self):
            self.conn_bytes = 0
            self.conn_started = time.monotonic()
            super().setup()

        def log_message(self, *args_):
            return

        def _pace(self, sent: int):
            if args.per_conn_rate > 0:
                self.conn_bytes += sent
                due = self.conn_started + self.conn_bytes / args.per_conn_rate
                now = time.monotonic()
                if due > now:
                    time.sleep(due - now)
            state.tokens.consume(sent)

        def do_GET(self):
            self.handle_request(head=False)

        def do_HEAD(self):
            self.handle_request(head=True)

        def handle_request(self, head: bool):
            if self.path == "/__stats":
                body = json.dumps(
                    {
                        "connections": state.connections,
                        "requests": state.requests,
                        "range_requests": state.range_requests,
                        "bytes_sent": state.bytes_sent,
                        "resets": state.resets,
                    }
                ).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            if not self.counted:
                self.counted = True
                with state.lock:
                    state.connections += 1
            with state.lock:
                state.requests += 1

            if args.latency_ms > 0:
                time.sleep(args.latency_ms / 1000.0)

            path = self.path.split("?", 1)[0]
            # The `.bin` aliases give the blobs a direct-download file
            # extension so apps that route by extension (Zylra) pick their
            # direct-download engine instead of yt-dlp.
            if path in ("/big", "/big.bin"):
                fd = state.big_fd
                total = state.big_size
                offset_base = 0
            elif path in ("/half", "/half.bin"):
                fd = state.big_fd
                total = state.big_size // 2
                offset_base = 0
            elif path.startswith("/small/"):
                try:
                    index = int(path.rsplit("/", 1)[1].removesuffix(".bin"))
                except ValueError:
                    self.send_error(404)
                    return
                fd = state.small_fd
                total = SMALL_SIZE
                offset_base = index * SMALL_SIZE
            else:
                self.send_error(404)
                return

            range_header = self.headers.get("Range")
            parsed = parse_range(range_header, total) if range_header else None
            if range_header:
                with state.lock:
                    state.range_requests += 1

            if parsed == "unsatisfiable":
                self.send_response(416)
                self.send_header("Content-Range", "bytes */%d" % total)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return

            if args.ranges == "on" and parsed:
                start, end = parsed
                status = 206
            elif args.ranges == "ignore" and parsed:
                # Advertises ranges but always replies with the whole body.
                start, end = 0, total - 1
                status = 200
            else:
                start, end = 0, total - 1
                status = 200

            length = end - start + 1
            self.send_response(status)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(length))
            self.send_header("Accept-Ranges", "bytes" if args.ranges != "off" else "none")
            self.send_header("ETag", '"bench-etag"')
            if status == 206:
                self.send_header("Content-Range", "bytes %d-%d/%d" % (start, end, total))
            self.end_headers()

            if head:
                return

            failing = args.reset_prob > 0 and random.random() < args.reset_prob
            cut_at = None
            if failing:
                cut_at = int(length * random.uniform(0.05, 0.70))
                with state.lock:
                    state.resets += 1

            remaining = length
            position = offset_base + start
            chunk_size = 64 * 1024
            try:
                while remaining > 0:
                    if cut_at is not None and length - remaining >= cut_at:
                        # Abrupt close: the client sees a short body.
                        self.close_connection = True
                        try:
                            self.connection.shutdown(socket.SHUT_RDWR)
                        except OSError:
                            pass
                        return
                    take = min(chunk_size, remaining)
                    if cut_at is not None:
                        take = min(take, max(1, cut_at - (length - remaining)))
                    data = os.pread(fd, take, position)
                    if not data:
                        break
                    self.wfile.write(data)
                    position += len(data)
                    remaining -= len(data)
                    with state.lock:
                        state.bytes_sent += len(data)
                    self._pace(len(data))
                self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError, OSError):
                self.close_connection = True

    return Handler


class Server(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, addr, handler, state):
        super().__init__(addr, handler)
        self.state = state

    def get_request(self):
        conn, addr = super().get_request()
        try:
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        except OSError:
            pass
        with self.state.lock:
            self.state.connections += 1
        return conn, addr


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument("--big", required=True)
    parser.add_argument("--small", required=True)
    parser.add_argument("--per-conn-rate", type=int, default=0)
    parser.add_argument("--total-cap", type=int, default=0)
    parser.add_argument("--latency-ms", type=int, default=0)
    parser.add_argument("--reset-prob", type=float, default=0.0)
    parser.add_argument("--ranges", choices=["on", "off", "ignore"], default="on")
    parser.add_argument("--info-file", default="")
    args = parser.parse_args()
    random.seed(1234)

    state = State(args)
    server = Server(("127.0.0.1", args.port), make_handler(state), state)
    port = server.server_address[1]
    if args.info_file:
        with open(args.info_file, "w") as handle:
            handle.write(json.dumps({"port": port}))
    print(port, flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
