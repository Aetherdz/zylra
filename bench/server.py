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
  --status-prob P       probability of answering a data request with --status-code
  --status-code N       429 or 503 for injected failures (default 429)
  --retry-after S       Retry-After header value for injected failures (default 1)
  --fail-first N        first N data requests get the injected failure; later ones succeed
  --max-conns N         cap concurrent active data connections (0 = unlimited).
                        Excess data connections are closed immediately before any
                        response and counted as rejected_connections. /__stats is
                        always exempt so tests can poll counters at the cap.
  --etag VALUE          ETag value (default bench-etag, emitted quoted)
  --no-etag             omit the ETag header
  --last-modified VALUE optional Last-Modified header
  --big2 PATH           alternate big blob served after --switch-after-requests
  --switch-after-requests N  switch /big and /half to --big2 after N data requests
  --bad-content-range MODE   corrupt 206 Content-Range: wrong-start, wrong-end,
                             wrong-total, missing
  --stall-after-bytes N send N body bytes then stall (see --stall-sec)
  --stall-sec S         how long a stalled response waits before closing (default 120)
  --require-cookie NAME=VALUE   data requests must carry this cookie pair
  --require-referer TEXT        data requests must carry a Referer containing TEXT
  --auth-response 403|html      reply when the auth check fails (default 403):
                                403 = forbidden, html = 200 text/html login page
"""
import argparse
import json
import os
import random
import select
import socket
import threading
import time
from datetime import timedelta, timezone
from email.utils import format_datetime, parsedate_to_datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SMALL_SIZE = 256 * 1024


def normalize_etag(value: str) -> str:
    value = value.strip()
    if value.startswith('W/"') and value.endswith('"'):
        return value
    if value.startswith('"') and value.endswith('"') and len(value) >= 2:
        return value
    return '"' + value + '"'


def variant_etag(value: str) -> str:
    if value.endswith('"'):
        return value[:-1] + '-v2"'
    return value + "-v2"


def bump_last_modified(value: str) -> str:
    if not value:
        return value
    try:
        parsed = parsedate_to_datetime(value)
    except (TypeError, ValueError):
        return value
    if parsed is None:
        return value
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return format_datetime(parsed + timedelta(seconds=1), usegmt=True)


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
        self.failures = 0
        self.rejected_connections = 0
        self.active_conns = 0
        self.switches = 0
        self.stalls = 0
        self.auth_rejected = 0
        self.tokens = Tokens(args.total_cap)
        self.big_fd = os.open(args.big, os.O_RDONLY)
        self.small_fd = os.open(args.small, os.O_RDONLY)
        self.big_size = os.fstat(self.big_fd).st_size
        self.big2_fd = None
        if args.big2:
            self.big2_fd = os.open(args.big2, os.O_RDONLY)
            big2_size = os.fstat(self.big2_fd).st_size
            if big2_size != self.big_size:
                raise SystemExit(
                    "error: --big2 size (%d) does not match --big size (%d)"
                    % (big2_size, self.big_size)
                )
        self.etag = None if args.no_etag else normalize_etag(args.etag)
        self.etag_v2 = variant_etag(self.etag) if self.etag else None
        self.last_modified = args.last_modified or None
        self.last_modified_v2 = (
            bump_last_modified(self.last_modified) if self.last_modified else None
        )
        self.switched = False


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
            self.conn_active = False
            super().setup()

        def finish(self):
            try:
                super().finish()
            except (OSError, ValueError):
                pass
            finally:
                if getattr(self, "conn_active", False):
                    with state.lock:
                        state.active_conns -= 1
                    self.conn_active = False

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

        def _stall(self, duration: float):
            deadline = time.monotonic() + max(0.0, duration)
            while True:
                left = deadline - time.monotonic()
                if left <= 0:
                    break
                try:
                    ready, _, _ = select.select(
                        [self.connection], [], [], min(0.05, left)
                    )
                except (OSError, ValueError):
                    break
                if ready:
                    try:
                        peek = self.connection.recv(1, socket.MSG_PEEK)
                    except OSError:
                        break
                    if peek == b"":
                        break
            self.close_connection = True
            try:
                self.connection.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

        def _drop_connection(self):
            self.close_connection = True
            try:
                self.connection.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            try:
                self.connection.close()
            except OSError:
                pass

        def _auth_ok(self):
            need_cookie = args.require_cookie.strip()
            if need_cookie:
                header = self.headers.get("Cookie", "")
                pairs = [part.strip() for part in header.split(";")]
                if need_cookie not in pairs:
                    return False
            need_ref = args.require_referer.strip()
            if need_ref:
                referer = self.headers.get("Referer", "")
                if need_ref not in referer:
                    return False
            return True

        def do_GET(self):
            self.handle_request(head=False)

        def do_HEAD(self):
            self.handle_request(head=True)

        def handle_request(self, head: bool):
            if self.path == "/__stats":
                with state.lock:
                    body = json.dumps(
                        {
                            "connections": state.connections,
                            "requests": state.requests,
                            "range_requests": state.range_requests,
                            "bytes_sent": state.bytes_sent,
                            "resets": state.resets,
                            "failures": state.failures,
                            "rejected_connections": state.rejected_connections,
                            "active_connections": state.active_conns,
                            "switches": state.switches,
                            "stalls": state.stalls,
                            "auth_rejected": state.auth_rejected,
                        }
                    ).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            # Cap concurrent data connections. /__stats was handled above and
            # stays reachable even when the cap is full.
            if args.max_conns > 0 and not self.conn_active:
                reject = False
                with state.lock:
                    if state.active_conns >= args.max_conns:
                        state.rejected_connections += 1
                        reject = True
                    else:
                        state.active_conns += 1
                        self.conn_active = True
                if reject:
                    # 503 with Retry-After matches how capped real servers
                    # answer excess connections (and lets the engine's host
                    # limit learning kick in instead of a generic reset).
                    self.send_response(503)
                    self.send_header("Retry-After", str(args.retry_after))
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    self.close_connection = True
                    return

            with state.lock:
                if not self.counted:
                    self.counted = True
                    state.connections += 1
                state.requests += 1
                request_number = state.requests
                if (
                    state.big2_fd is not None
                    and not state.switched
                    and args.switch_after_requests > 0
                    and request_number > args.switch_after_requests
                ):
                    state.switched = True
                    state.switches += 1
                switched = state.switched
                inject = False
                if args.fail_first > 0 and request_number <= args.fail_first:
                    inject = True
                elif args.status_prob > 0 and random.random() < args.status_prob:
                    inject = True
                if inject:
                    state.failures += 1

            if args.latency_ms > 0:
                time.sleep(args.latency_ms / 1000.0)

            if inject:
                self.send_response(args.status_code)
                self.send_header("Retry-After", str(args.retry_after))
                self.send_header("Content-Length", "0")
                self.end_headers()
                return

            path = self.path.split("?", 1)[0]
            if not self._auth_ok():
                with state.lock:
                    state.auth_rejected += 1
                if args.auth_response == "html":
                    body = (
                        b"<!doctype html><html><head><title>Sign in</title></head>"
                        b"<body><form method=\"post\">Sign in to download</form></body></html>"
                    )
                    self.send_response(200)
                    self.send_header("Content-Type", "text/html; charset=utf-8")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    if not head:
                        try:
                            self.wfile.write(body)
                        except (BrokenPipeError, ConnectionResetError):
                            pass
                    return
                body = b"<html><body>403 forbidden</body></html>"
                self.send_response(403)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                if not head:
                    try:
                        self.wfile.write(body)
                    except (BrokenPipeError, ConnectionResetError):
                        pass
                return
            uses_big = True
            # The `.bin` aliases give the blobs a direct-download file
            # extension so apps that route by extension (Zylra) pick their
            # direct-download engine instead of yt-dlp.
            if path in ("/big", "/big.bin"):
                fd = (
                    state.big2_fd
                    if switched and state.big2_fd is not None
                    else state.big_fd
                )
                total = state.big_size
                offset_base = 0
            elif path in ("/half", "/half.bin"):
                fd = (
                    state.big2_fd
                    if switched and state.big2_fd is not None
                    else state.big_fd
                )
                total = state.big_size // 2
                offset_base = 0
            elif path.startswith("/small/"):
                uses_big = False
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

            current_etag = (
                state.etag_v2 if switched and uses_big else state.etag
            )
            current_lm = (
                state.last_modified_v2
                if switched and uses_big
                else state.last_modified
            )

            range_header = self.headers.get("Range")
            parsed = parse_range(range_header, total) if range_header else None
            if range_header:
                with state.lock:
                    state.range_requests += 1

            if_range = self.headers.get("If-Range")
            if if_range is not None:
                if_range = if_range.strip()
                if current_etag is not None:
                    if_range_ok = if_range == current_etag
                elif current_lm is not None:
                    if_range_ok = if_range == current_lm
                else:
                    if_range_ok = False
                if not if_range_ok:
                    # Validator changed/does not match: ignore Range, full 200.
                    parsed = None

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
            if current_etag is not None:
                self.send_header("ETag", current_etag)
            if current_lm is not None:
                self.send_header("Last-Modified", current_lm)
            if status == 206:
                if args.bad_content_range == "missing":
                    pass
                elif args.bad_content_range:
                    cr_start, cr_end, cr_total = start, end, total
                    if args.bad_content_range == "wrong-start":
                        cr_start += 1
                    elif args.bad_content_range == "wrong-end":
                        if cr_end + 1 < total:
                            cr_end += 1
                        else:
                            cr_end = max(0, cr_end - 1)
                    elif args.bad_content_range == "wrong-total":
                        cr_total += 1
                    self.send_header(
                        "Content-Range",
                        "bytes %d-%d/%d" % (cr_start, cr_end, cr_total),
                    )
                else:
                    self.send_header(
                        "Content-Range", "bytes %d-%d/%d" % (start, end, total)
                    )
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
            stall_at = args.stall_after_bytes if args.stall_after_bytes >= 0 else None
            sent_body = 0
            if stall_at == 0:
                with state.lock:
                    state.stalls += 1
                try:
                    self.wfile.flush()
                except OSError:
                    pass
                self._stall(args.stall_sec)
                return
            try:
                while remaining > 0:
                    if stall_at is not None and sent_body >= stall_at:
                        with state.lock:
                            state.stalls += 1
                        try:
                            self.wfile.flush()
                        except OSError:
                            pass
                        self._stall(args.stall_sec)
                        return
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
                    if stall_at is not None and sent_body < stall_at:
                        take = min(take, stall_at - sent_body)
                    data = os.pread(fd, take, position)
                    if not data:
                        break
                    self.wfile.write(data)
                    position += len(data)
                    remaining -= len(data)
                    sent_body += len(data)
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
    parser.add_argument("--status-prob", type=float, default=0.0)
    parser.add_argument("--status-code", type=int, choices=[429, 503], default=429)
    parser.add_argument("--retry-after", type=int, default=1)
    parser.add_argument("--fail-first", type=int, default=0)
    parser.add_argument("--max-conns", type=int, default=0)
    parser.add_argument("--etag", default="bench-etag")
    parser.add_argument("--no-etag", action="store_true")
    parser.add_argument("--last-modified", default="")
    parser.add_argument("--big2", default="")
    parser.add_argument("--switch-after-requests", type=int, default=0)
    parser.add_argument(
        "--bad-content-range",
        choices=["wrong-start", "wrong-end", "wrong-total", "missing"],
        default=None,
    )
    parser.add_argument("--stall-after-bytes", type=int, default=-1)
    parser.add_argument("--stall-sec", type=float, default=120.0)
    parser.add_argument("--require-cookie", default="")
    parser.add_argument("--require-referer", default="")
    parser.add_argument("--auth-response", choices=["403", "html"], default="403")
    args = parser.parse_args()
    if bool(args.big2) != (args.switch_after_requests > 0):
        parser.error("--big2 and --switch-after-requests must be used together")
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
