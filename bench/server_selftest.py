#!/usr/bin/env python3
"""Self-test for bench/server.py fault-injection knobs (stdlib only).

Run with: python3 bench/server_selftest.py
"""
import http.client
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SERVER = os.path.join(HERE, "server.py")
SMALL_SIZE = 256 * 1024


class ServerProcess:
    def __init__(self, big, small, *extra):
        self.proc = subprocess.Popen(
            [
                sys.executable,
                SERVER,
                "--port",
                "0",
                "--big",
                big,
                "--small",
                small,
                *extra,
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        line = self.proc.stdout.readline().strip()
        if not line:
            err = self.proc.stderr.read()
            raise RuntimeError("server failed to start: %s" % err)
        self.port = int(line)

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc, tb):
        self.stop()

    def stop(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=3)
        for stream in (self.proc.stdout, self.proc.stderr):
            try:
                stream.close()
            except Exception:
                pass

    def request(self, path="/big.bin", method="GET", headers=None, timeout=5.0):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=timeout)
        try:
            conn.request(method, path, headers=headers or {})
            resp = conn.getresponse()
            body = resp.read()
            hdrs = {k.lower(): v for k, v in resp.getheaders()}
            return resp.status, hdrs, body
        finally:
            conn.close()

    def stats(self):
        status, headers, body = self.request("/__stats")
        assert status == 200, status
        return json.loads(body.decode())


def recv_http_response(sock):
    sock.settimeout(2.0)
    data = b""
    while b"\r\n\r\n" not in data:
        chunk = sock.recv(4096)
        if not chunk:
            return None, {}, data
        data += chunk
    head, _, rest = data.partition(b"\r\n\r\n")
    lines = head.decode("latin1").split("\r\n")
    status = int(lines[0].split()[1])
    headers = {}
    for line in lines[1:]:
        key, _, value = line.partition(":")
        headers[key.strip().lower()] = value.strip()
    length = int(headers.get("content-length", "0"))
    while len(rest) < length:
        chunk = sock.recv(4096)
        if not chunk:
            break
        rest += chunk
    return status, headers, rest[:length]


class ServerSelfTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmpdir = tempfile.TemporaryDirectory()
        cls.big_path = os.path.join(cls.tmpdir.name, "big.bin")
        cls.big2_path = os.path.join(cls.tmpdir.name, "big2.bin")
        cls.small_path = os.path.join(cls.tmpdir.name, "small.bin")
        cls.big_size = 64 * 1024
        cls.big = bytes((i % 251 for i in range(cls.big_size)))
        cls.big2 = bytes(((i * 7 + 3) % 251 for i in range(cls.big_size)))
        with open(cls.big_path, "wb") as handle:
            handle.write(cls.big)
        with open(cls.big2_path, "wb") as handle:
            handle.write(cls.big2)
        with open(cls.small_path, "wb") as handle:
            handle.write(b"\x5a" * SMALL_SIZE)

    @classmethod
    def tearDownClass(cls):
        cls.tmpdir.cleanup()

    def server(self, *extra):
        return ServerProcess(self.big_path, self.small_path, *extra)

    def test_range_etag_last_modified_if_range(self):
        lm = "Wed, 21 Oct 2015 07:28:00 GMT"
        with self.server("--last-modified", lm) as srv:
            status, headers, body = srv.request(
                headers={"Range": "bytes=10-19", "If-Range": '"bench-etag"'}
            )
            self.assertEqual(status, 206)
            self.assertEqual(headers.get("etag"), '"bench-etag"')
            self.assertEqual(headers.get("last-modified"), lm)
            self.assertEqual(headers.get("content-range"), "bytes 10-19/%d" % self.big_size)
            self.assertEqual(headers.get("accept-ranges"), "bytes")
            self.assertEqual(body, self.big[10:20])

            # Matching If-Range keeps the 206.
            status, headers, body = srv.request(
                headers={"Range": "bytes=0-9", "If-Range": '"bench-etag"'}
            )
            self.assertEqual(status, 206)
            self.assertEqual(body, self.big[0:10])

            # Mismatched If-Range falls back to a full 200.
            status, headers, body = srv.request(
                headers={"Range": "bytes=0-9", "If-Range": '"other-etag"'}
            )
            self.assertEqual(status, 200)
            self.assertNotIn("content-range", headers)
            self.assertEqual(body, self.big)

            stats = srv.stats()
            for key in (
                "connections",
                "requests",
                "range_requests",
                "bytes_sent",
                "resets",
                "failures",
                "rejected_connections",
                "active_connections",
                "switches",
                "stalls",
            ):
                self.assertIn(key, stats)

    def test_no_etag_uses_last_modified_for_if_range(self):
        lm = "Wed, 21 Oct 2015 07:28:00 GMT"
        with self.server("--no-etag", "--last-modified", lm) as srv:
            status, headers, body = srv.request()
            self.assertEqual(status, 200)
            self.assertNotIn("etag", headers)
            self.assertEqual(headers.get("last-modified"), lm)

            status, headers, body = srv.request(
                headers={"Range": "bytes=0-9", "If-Range": lm}
            )
            self.assertEqual(status, 206)
            self.assertEqual(body, self.big[0:10])

            status, headers, body = srv.request(
                headers={"Range": "bytes=0-9", "If-Range": "Wed, 21 Oct 2015 07:28:01 GMT"}
            )
            self.assertEqual(status, 200)
            self.assertEqual(body, self.big)

    def test_fail_first_and_retry_after(self):
        with self.server(
            "--fail-first", "1", "--status-code", "429", "--retry-after", "2"
        ) as srv:
            status, headers, body = srv.request(
                headers={"Range": "bytes=0-9"}
            )
            self.assertEqual(status, 429)
            self.assertEqual(headers.get("retry-after"), "2")
            self.assertEqual(body, b"")

            status, headers, body = srv.request(
                headers={"Range": "bytes=0-9"}
            )
            self.assertEqual(status, 206)
            self.assertNotIn("retry-after", headers)
            self.assertEqual(body, self.big[0:10])

            self.assertEqual(srv.stats()["failures"], 1)

    def test_status_prob_and_503(self):
        with self.server(
            "--status-prob", "1", "--status-code", "503", "--retry-after", "3"
        ) as srv:
            status, headers, body = srv.request()
            self.assertEqual(status, 503)
            self.assertEqual(headers.get("retry-after"), "3")
            self.assertEqual(body, b"")
            self.assertEqual(srv.stats()["failures"], 1)

    def test_max_conns_rejects_excess(self):
        with self.server("--max-conns", "2") as srv:
            held = []
            try:
                for _ in range(2):
                    sock = socket.create_connection(("127.0.0.1", srv.port), timeout=2)
                    sock.sendall(
                        b"GET /big.bin HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes=0-15\r\n\r\n"
                    )
                    status, headers, body = recv_http_response(sock)
                    self.assertEqual(status, 206)
                    self.assertEqual(body, self.big[0:16])
                    held.append(sock)

                extra = socket.create_connection(("127.0.0.1", srv.port), timeout=2)
                try:
                    extra.sendall(b"GET /big.bin HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                    status, headers, body = recv_http_response(extra)
                    self.assertEqual(status, 503)
                    self.assertEqual(headers.get("retry-after"), "1")
                    self.assertEqual(body, b"")
                finally:
                    extra.close()

                # /__stats remains reachable while the cap is saturated.
                stats = srv.stats()
                self.assertEqual(stats["active_connections"], 2)
                self.assertGreaterEqual(stats["rejected_connections"], 1)
            finally:
                for sock in held:
                    sock.close()

    def test_switch_after_requests_changes_body_and_etag(self):
        with self.server(
            "--big2",
            self.big2_path,
            "--switch-after-requests",
            "1",
            "--last-modified",
            "Wed, 21 Oct 2015 07:28:00 GMT",
        ) as srv:
            status, headers, body = srv.request(headers={"Range": "bytes=0-31"})
            self.assertEqual(status, 206)
            self.assertEqual(headers.get("etag"), '"bench-etag"')
            self.assertEqual(headers.get("last-modified"), "Wed, 21 Oct 2015 07:28:00 GMT")
            self.assertEqual(body, self.big[0:32])

            status, headers, body = srv.request(headers={"Range": "bytes=0-31"})
            self.assertEqual(status, 206)
            self.assertEqual(headers.get("etag"), '"bench-etag-v2"')
            self.assertEqual(headers.get("last-modified"), "Wed, 21 Oct 2015 07:28:01 GMT")
            self.assertEqual(body, self.big2[0:32])

            # Old validator no longer satisfies If-Range after the switch.
            status, headers, body = srv.request(
                headers={"Range": "bytes=0-31", "If-Range": '"bench-etag"'}
            )
            self.assertEqual(status, 200)
            self.assertEqual(body, self.big2)
            self.assertEqual(srv.stats()["switches"], 1)

    def test_bad_content_range_modes(self):
        expected = {
            "wrong-start": ("11", "19", str(self.big_size)),
            "wrong-end": ("10", "20", str(self.big_size)),
            "wrong-total": ("10", "19", str(self.big_size + 1)),
        }
        for mode in ("wrong-start", "wrong-end", "wrong-total", "missing"):
            with self.subTest(mode=mode), self.server(
                "--bad-content-range", mode
            ) as srv:
                status, headers, body = srv.request(headers={"Range": "bytes=10-19"})
                self.assertEqual(status, 206)
                self.assertEqual(body, self.big[10:20])
                if mode == "missing":
                    self.assertNotIn("content-range", headers)
                else:
                    value = headers.get("content-range", "")
                    self.assertTrue(value.startswith("bytes "), value)
                    span, total = value[len("bytes "):].split("/")
                    start, end = span.split("-")
                    self.assertEqual((start, end, total), expected[mode])

    def test_stall_after_bytes_hangs_then_closes(self):
        with self.server("--stall-after-bytes", "1024", "--stall-sec", "1") as srv:
            sock = socket.create_connection(("127.0.0.1", srv.port), timeout=5)
            try:
                sock.settimeout(5.0)
                start = time.monotonic()
                sock.sendall(b"GET /big.bin HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                received = b""
                while True:
                    try:
                        chunk = sock.recv(4096)
                    except ConnectionResetError:
                        break
                    if not chunk:
                        break
                    received += chunk
                elapsed = time.monotonic() - start
            finally:
                sock.close()
            head, _, body = received.partition(b"\r\n\r\n")
            self.assertIn(b" 200 ", head)
            self.assertEqual(body, self.big[:1024])
            self.assertGreaterEqual(elapsed, 0.7)
            self.assertLess(elapsed, 4.0)
            stats = srv.stats()
            self.assertEqual(stats["stalls"], 1)
            self.assertEqual(stats["bytes_sent"], 1024)


if __name__ == "__main__":
    unittest.main(verbosity=2)
