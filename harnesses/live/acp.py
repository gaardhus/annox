"""Small ACP v1 stdio client for a single dedicated review session."""

import json
import os
import sys


def permission(params):
    # Never choose a persistent grant. Without a terminal, fail closed.
    options = {o["kind"]: o["optionId"] for o in params["options"]}
    choice = "reject_once"
    if sys.stdin.isatty() and "allow_once" in options:
        print(
            "ACP tool request:",
            json.dumps(params["toolCall"], indent=2),
            file=sys.stderr,
        )
        print("Allow once? [y/N] ", end="", file=sys.stderr, flush=True)
        if sys.stdin.readline().strip().lower() == "y":
            choice = "allow_once"
    else:
        print(
            "Declining ACP request without interactive one-time approval.",
            file=sys.stderr,
        )
    if choice in options:
        return {"outcome": "selected", "optionId": options[choice]}
    return {"outcome": "cancelled"}


class ACP:
    def __init__(self, command, auth_method=None):
        self.auth_method = auth_method
        self.command = command
        self.request_id = 0
        self.session = None

    def request(self, method, **params):
        self.request_id += 1
        self.method = method
        return {
            "jsonrpc": "2.0",
            "id": self.request_id,
            "method": method,
            "params": params,
        }

    def start(self, send):
        send(self.request("initialize", protocolVersion=1, clientCapabilities={}))

    def receive(self, message, send):
        if "method" in message:
            params = message.get("params", {})
            if "id" in message:
                response = {"jsonrpc": "2.0", "id": message["id"]}
                if (
                    message["method"] == "session/request_permission"
                    and self.session
                    and params.get("sessionId") == self.session
                ):
                    response["result"] = {"outcome": permission(params)}
                else:
                    response["error"] = {
                        "code": -32601,
                        "message": "Method not supported",
                    }
                send(response)
            elif (
                message["method"] == "session/update"
                and params.get("sessionId") == self.session
            ):
                update = params["update"]
                if update["sessionUpdate"] == "agent_message_chunk":
                    print(update["content"].get("text", ""), end="", flush=True)
            return

        if message["id"] != self.request_id or not self.method:
            raise RuntimeError("Unexpected ACP response")
        method, self.method = self.method, None
        if "error" in message:
            raise RuntimeError(f"{method}: {message['error']}")
        result = message["result"]
        if method == "initialize":
            if result["protocolVersion"] != 1:
                raise RuntimeError("Agent does not support ACP v1")
            if self.auth_method and any(
                auth["id"] == self.auth_method for auth in result.get("authMethods", [])
            ):
                send(self.request("authenticate", methodId=self.auth_method))
                return
        if method in ("initialize", "authenticate"):
            send(self.request("session/new", cwd=os.getcwd(), mcpServers=[]))
        elif method == "session/new":
            self.session = result["sessionId"]
            return True
        else:
            print(flush=True)
            if result["stopReason"] != "end_turn":
                raise RuntimeError(f"ACP turn stopped: {result['stopReason']}")
            return True

    def prompt(self, text):
        return self.request(
            "session/prompt",
            sessionId=self.session,
            prompt=[{"type": "text", "text": text}],
        )
