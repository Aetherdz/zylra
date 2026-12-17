#!/usr/bin/env python3
"""Stub Zylra desktop app for the control-plane harness (dev-only).

Listens on the same per-user socket/pipe the real app creates and answers the
extension protocol frames. Behaviour is selected through environment variables:

  ZYLRA_STUB_MODE       normal | delayed | hung | hang_once | close_after_first
  ZYLRA_STUB_DELAY_MS   delay before binding (delayed mode)
  ZYLRA_STUB_LOG        path to append one JSON line per received frame
  ZYLRA_STUB_APP_DATA   override the app-data directory
"""
import json
import os
import socket
import struct
import sys
import threading
import time


def app_data_dir() -> str:
    override = os.environ.get("ZYLRA_STUB_APP_DATA")
    if override:
        return override
    if os.name == "nt":
        base = os.environ.get("APPDATA", "")
        return os.path.join(base, "app.zylra.desktop")
    base = os.environ.get("XDG_DATA_HOME") or os.path.join(
        os.environ.get("HOME", "/tmp"), ".local/share"
    )
    return os.path.join(base, "app.zylra.desktop")


def log(entry: dict) -> None:
    path = os.environ.get("ZYLRA_STUB_LOG")
    if not path:
        return
    entry["at"] = time.time()
    try:
        with open(path, "a", encoding="utf-8") as handle:
            handle.write(json.dumps(entry) + "\n")
    except OSError:
        pass


def reply_for(frame: dict) -> dict:
    kind = frame.get("type", "")
    ident = frame.get("id")
    payload = frame.get("payload") or {}
    if kind == "hello":
        out = {
            "appVersion": "0.5.4",
            "protocol": {"min": 1, "max": 1},
            "appRunning": True,
            "hostVersion": "",
            "seenToken": payload.get("token", ""),
        }
    elif kind == "enqueue":
        out = {"jobId": 1, "duplicate": False}
    elif kind == "probe":
        out = {
            "url": payload.get("url", ""),
            "engine": "idm",
            "title": "stub",
            "extractor": "stub",
            "thumbnail": "",
            "duration": "",
            "formats": [],
        }
    elif kind == "listJobs":
        out = {"jobs": []}
    else:
        out = {}
    envelope = {"v": 1, "type": kind, "payload": out}
    if ident is not None:
        envelope["id"] = ident
    return envelope


def read_exact(conn, count: int) -> bytes:
    data = b""
    while len(data) < count:
        chunk = conn.recv(count - len(data))
        if not chunk:
            raise EOFError
        data += chunk
    return data


def read_frame(conn):
    header = read_exact(conn, 4)
    (length,) = struct.unpack("<I", header)
    body = read_exact(conn, length)
    return json.loads(body.decode("utf-8"))


def write_frame(conn, envelope: dict) -> None:
    body = json.dumps(envelope, separators=(",", ":")).encode("utf-8")
    conn.sendall(struct.pack("<I", len(body)) + body)


def serve_connection(conn, mode: str, close_after: int):
    try:
        if mode == "hung":
            # Accept and hold the connection open without reading or answering.
            while True:
                time.sleep(0.5)
            return
        count = 0
        while True:
            try:
                frame = read_frame(conn)
            except (EOFError, OSError):
                return
            log({"event": "frame", "type": frame.get("type"), "payload": frame.get("payload")})
            envelope = reply_for(frame)
            write_frame(conn, envelope)
            count += 1
            if mode == "close_after_first" and count >= close_after:
                return
    except (OSError, ValueError):
        pass
    finally:
        try:
            conn.close()
        except OSError:
            pass


def main() -> int:
    mode = os.environ.get("ZYLRA_STUB_MODE", "normal")
    delay = int(os.environ.get("ZYLRA_STUB_DELAY_MS", "0"))
    close_after = int(os.environ.get("ZYLRA_STUB_CLOSE_AFTER", "1"))
    directory = app_data_dir()
    os.makedirs(directory, exist_ok=True)
    if delay > 0:
        time.sleep(delay / 1000.0)

    if os.name == "nt":
        # Windows named pipe server is provided by the compiled stub binary.
        print("stub_app.py: use the compiled Windows stub", file=sys.stderr)
        return 2

    path = os.path.join(directory, "zylra-ipc.sock")
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass
    server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    server.bind(path)
    server.listen(16)
    log({"event": "listening", "path": path, "mode": mode})
    try:
        accepted = 0
        while True:
            conn, _ = server.accept()
            accepted += 1
            if mode == "hang_once" and accepted == 1:
                # First connection never reads or answers; later connections work.
                threading.Thread(target=serve_connection, args=(conn, "hung", close_after), daemon=True).start()
            else:
                threading.Thread(
                    target=serve_connection,
                    args=(conn, "normal" if mode == "hang_once" else mode, close_after),
                    daemon=True,
                ).start()
    finally:
        try:
            os.unlink(path)
        except OSError:
            pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
