import json
import subprocess
import threading


class Fault(Exception):
    pass


class Channel:
    def __init__(self, binary, store=None):
        command = [binary, "0"]
        if store is not None:
            command.append(store)
        self._lock = threading.Lock()
        self._p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def __call__(self, *frame):
        payload = json.dumps(frame, separators=(",", ":"), allow_nan=False).encode() + b"\n"
        if len(payload) >= 1 << 24:
            raise Fault(4, len(payload))
        with self._lock:
            self._p.stdin.write(payload)
            self._p.stdin.flush()
            reply = self._p.stdout.readline()
        if not reply:
            raise Fault(11, self._p.poll())
        data = json.loads(reply)
        if data[0] == -1:
            raise Fault(*data[1:])
        return data

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        with self._lock:
            self._p.stdin.close()
            self._p.stdout.close()
            status = self._p.wait()
        if status and exc[0] is None:
            raise Fault(11, status)
