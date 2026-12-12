#!/usr/bin/env python3
"""Independent Python/libzmq participant for Aviary structured delegation.

The service is a trusted-network service; participant labels are not credentials.
Supply and retain stable identities for every submission and unchanged retry.
"""
import argparse
import json
import sys

from operator_client import Client


def positive_id(value):
    if type(value) is not int or value <= 0:
        raise RuntimeError("invalid receipt; acceptance unknown, retry unchanged")
    return value


def message_receipt(result):
    positive_id(result.get("id"))
    audience = result.get("audience_size")
    if audience is not None and (type(audience) is not int or audience <= 0):
        raise RuntimeError("invalid audience receipt; acceptance unknown, retry unchanged")
    if result.get("listener_presence", "unknown") != "unknown":
        raise RuntimeError("invalid listener receipt; acceptance unknown, retry unchanged")


def read_page(client, operation, key, offset):
    if offset < 0:
        raise ValueError("offset must be nonnegative")
    page = client.call(dict(operation, offset=offset))
    items = page.get(key)
    next_offset = page.get("next_offset")
    if "next_offset" not in page or not isinstance(items, list) or (next_offset is not None and (type(next_offset) is not int or not items or next_offset != offset + len(items))):
        raise RuntimeError("invalid page")
    return page


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("address", help="trusted service host:port")
    sub = parser.add_subparsers(dest="command", required=True)
    publish = sub.add_parser("publish", help="publish one capability declaration")
    for name in ("identity", "participant", "capability"):
        publish.add_argument(name)
    discover = sub.add_parser("discover", help="list exact capability declarations and optional listener observations")
    discover.add_argument("capability")
    discover.add_argument("--offset", type=int, default=0)
    discover.add_argument("--observe-listener", action="store_true", help="request transient participant listener evidence")
    delegate = sub.add_parser("delegate", help="submit a direct work request")
    for name in ("identity", "channel", "sender", "recipient", "work_key", "capability", "task"):
        delegate.add_argument(name)
    inbox = sub.add_parser("inbox", help="list this participant's structured delegation requests")
    inbox.add_argument("participant")
    inbox.add_argument("--offset", type=int, default=0)
    respond = sub.add_parser("respond", help="respond to one delegation request")
    for name in ("identity", "request_id", "sender", "work_key", "status", "result"):
        respond.add_argument(name, type=int if name == "request_id" else str)
    response = sub.add_parser("response", help="retrieve and validate a correlated response")
    response.add_argument("request_id", type=int)
    response.add_argument("work_key")
    args = parser.parse_args()
    client = Client(args.address)
    try:
        if args.command == "publish":
            result = client.call({"op":"publish_capabilities", "identity":args.identity, "kind":"participant", "name":args.participant, "capabilities":[args.capability]})
            positive_id(result.get("id"))
            if result.get("kind") != "participant" or result.get("name") != args.participant or result.get("capabilities") != [args.capability]:
                raise RuntimeError("mismatched declaration receipt; acceptance unknown, retry unchanged")
        elif args.command == "discover":
            operation = {"op":"discover_capabilities", "capability":args.capability}
            if args.observe_listener:
                operation["observe_listener"] = True
            result = read_page(client, operation, "matches", args.offset)
        elif args.command == "delegate":
            result = client.call({"op":"delegate_work", "delegation":{"identity":args.identity, "channel":args.channel, "sender":args.sender, "recipient":args.recipient, "work_key":args.work_key, "capability":args.capability, "task":args.task}})
            message_receipt(result)
        elif args.command == "inbox":
            requests = []
            page = read_page(client, {"op":"inbox_page", "participant":args.participant}, "messages", args.offset)
            for item in page["messages"]:
                if not isinstance(item, dict) or not isinstance(item.get("message"), dict):
                    raise RuntimeError("invalid inbox item")
                message = item["message"]
                try:
                    context = json.loads(message.get("context") or "null")
                except (TypeError, ValueError):
                    continue
                if not isinstance(context, dict) or context.get("kind") != "delegation_request":
                    continue
                if type(context.get("version")) is not int or context["version"] != 1 or not isinstance(context.get("work_key"), str) or not context["work_key"].strip() or not isinstance(context.get("capability"), str) or not context["capability"].strip() or message.get("expects_reply") is not True or message.get("target") != {"kind":"participant", "name":args.participant}:
                    raise RuntimeError("invalid structured delegation request")
                positive_id(item.get("id"))
                requests.append(item)
            result = {"requests":requests, "next_offset":page["next_offset"]}
        elif args.command == "respond":
            result = client.call({"op":"respond_delegation", "response":{"identity":args.identity, "request_id":args.request_id, "sender":args.sender, "work_key":args.work_key, "status":args.status, "result":args.result}})
            message_receipt(result)
            if type(result.get("request_id")) is not int or result["request_id"] != args.request_id:
                raise RuntimeError("mismatched receipt; acceptance unknown, retry unchanged")
        else:
            result = client.call({"op":"get_message_response", "id":args.request_id})
            if type(result.get("id")) is not int or result["id"] != args.request_id:
                raise RuntimeError("mismatched response request")
            if "response" not in result:
                raise RuntimeError("response state missing")
            item = result["response"]
            if item is None:
                result = {"request_id":args.request_id, "response":None}
            else:
                if not isinstance(item, dict) or not isinstance(item.get("message"), dict):
                    raise RuntimeError("invalid response record")
                positive_id(item.get("id"))
                body = json.loads(item["message"]["body"])
                if not isinstance(body, dict) or body.get("kind") != "delegation_response" or (type(body.get("version")) is not int or body["version"] != 1) or body.get("work_key") != args.work_key or body.get("status") not in ("completed", "blocked", "declined") or not isinstance(body.get("result"), str) or not body["result"].strip():
                    raise RuntimeError("response does not match the structured request")
                result = {"request_id":args.request_id, "response_id":item["id"], "response":body}
        print(json.dumps(result, ensure_ascii=False))
    finally:
        client.close()


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, ValueError, KeyError, TypeError) as exc:
        mutation = len(sys.argv) > 2 and sys.argv[2] in {"publish", "delegate", "respond"}
        suffix = "; a submitted operation may have committed; retry unchanged" if mutation else ""
        print(f"{exc}{suffix}", file=sys.stderr)
        sys.exit(1)
