"""Check the MCP server in the extracted native FLUVI executable."""

from http.client import HTTPConnection
import json
import socket
import subprocess
import sys
import time
from urllib.parse import urlsplit


HOST = "127.0.0.1"
PORT = 43489
VERSION = "2025-11-25"


def can_connect():
    try:
        with socket.create_connection((HOST, PORT), timeout=0.25):
            return True
    except ConnectionRefusedError:
        return False


def post(method, params, *, message_id=None, session=None, endpoint=None):
    message = {"jsonrpc": "2.0", "method": method, "params": params}
    headers = {
        "Accept": "application/json, text/event-stream",
        "Content-Type": "application/json",
    }
    if message_id is not None:
        message["id"] = message_id
    if session is not None:
        headers.update({"Mcp-Session-Id": session, "Mcp-Protocol-Version": VERSION})

    connection = HTTPConnection(HOST, endpoint.port if endpoint else PORT, timeout=5)
    try:
        connection.request("POST", endpoint.path if endpoint else "/mcp", json.dumps(message), headers)
        response = connection.getresponse()
        expected = 202 if message_id is None else 200
        if response.status != expected:
            raise RuntimeError(f"{method}: expected HTTP {expected}, got {response.status}")
        body = response.read().decode()
        if message_id is None:
            return None, None
        if response.getheader("Content-Type").startswith("text/event-stream"):
            messages = [json.loads(line[5:]) for line in body.splitlines()
                        if line.startswith("data:") and line[5:].strip()]
            reply = next(item for item in messages if item.get("id") == message_id)
        else:
            reply = json.loads(body)
        return reply["result"], response.getheader("Mcp-Session-Id")
    finally:
        connection.close()


def initialize(endpoint=None):
    initialized, session = post("initialize", {
        "protocolVersion": VERSION,
        "clientInfo": {"name": "FLUVI package check", "version": "1"},
        "capabilities": {},
    }, message_id=1, endpoint=endpoint)
    if not session or initialized["serverInfo"]["name"] != "FLUVI":
        raise RuntimeError("Expected a session from the packaged FLUVI process")
    post("notifications/initialized", {}, session=session, endpoint=endpoint)
    return session


def check(executable):
    if can_connect():
        raise RuntimeError(f"Port {PORT} is already in use")
    with subprocess.Popen([executable, "--headless"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as headless:
        endpoint = urlsplit(headless.stdout.readline().decode().strip())
        if endpoint.hostname != HOST or not endpoint.port or endpoint.port == PORT:
            raise RuntimeError("Expected a separate headless loopback URL")
        research = initialize(endpoint)
        check_desktop(executable, endpoint, research)
        headless.stdin.close()
        if headless.wait(timeout=10):
            raise RuntimeError("Headless shutdown failed")


def check_desktop(executable, endpoint, research):
    with subprocess.Popen([executable, "--smoke-frames", "180"]) as app:
        try:
            deadline = time.monotonic() + 60
            while not can_connect():
                if app.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("Packaged FLUVI did not start the MCP listener")
                time.sleep(0.05)

            session = initialize()
            created, _ = post("tools/call", {"name": "project_new"}, message_id=2,
                              session=research, endpoint=endpoint)
            if created["structuredContent"].get("saved") is not False:
                raise RuntimeError("Failed to create an isolated headless map")
            backend, _ = post("tools/call", {"name": "backend_capabilities"}, message_id=2, session=session)
            if backend["structuredContent"]["backend"] != "desktop":
                raise RuntimeError("Headless creation changed the desktop endpoint")
            tools, _ = post("tools/list", {}, message_id=5, session=session)
            expected = {"backend_capabilities", "map_snapshot", "project_new", "project_import", "workspace_replace"}
            if not expected <= {tool["name"] for tool in tools["tools"]}:
                raise RuntimeError(f"Unexpected desktop tools: {tools}")
            result, _ = post("tools/call", {"name": "map_snapshot"}, message_id=3, session=session)
            if result.get("isError") is not True or result["structuredContent"]["code"] != "access_denied":
                raise RuntimeError("A client without desktop approval must not read the map")
            result, _ = post("tools/call", {"name": "workspace_replace", "arguments": {"source": "blank"}},
                             message_id=4, session=session)
            if result.get("isError") is not True or result["structuredContent"]["code"] != "access_denied":
                raise RuntimeError("Unapproved desktop replacement")
            connection = HTTPConnection(HOST, PORT, timeout=5)
            try:
                connection.request("DELETE", "/mcp", headers={
                    "Mcp-Session-Id": session, "Mcp-Protocol-Version": VERSION,
                })
                if connection.getresponse().status != 202:
                    raise RuntimeError("MCP disconnect failed")
            finally:
                connection.close()
            if app.poll() is not None or not can_connect():
                raise RuntimeError("Desktop stopped on MCP disconnect")
            if app.wait(timeout=90):
                raise RuntimeError(f"Packaged FLUVI smoke check exited with {app.returncode}")
            if can_connect():
                raise RuntimeError("The packaged FLUVI listener remained open after exit")
            print("Packaged FLUVI MCP: initialized, discovered tools, denied ungranted access, closed listener.")
        finally:
            if app.poll() is None:
                app.kill()


if __name__ == "__main__":
    check(sys.argv[1])
