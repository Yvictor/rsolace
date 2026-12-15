"""Offline contract checks for the native module and its type stub."""

import ast
import inspect
from pathlib import Path

import pytest

from pyrsolace import Client, Event, ReturnCode, SessionCapability, SubscribeFlag


stub = ast.parse((Path(__file__).parents[1] / "pyrsolace.pyi").read_text())
classes = {node.name: node.body for node in stub.body if isinstance(node, ast.ClassDef)}
methods = {node.name: node for node in classes["Client"] if isinstance(node, ast.FunctionDef)}


@pytest.mark.parametrize("action", ["subscribe", "unsubscribe"])
def test_client_subscription_contract(action):
    client = Client()
    for name, order in [
        ("endpoint_" + action, ("client_name", "flag", "topic")),
        (action + "_for_client", ("topic", "client_name", "flag")),
    ]:
        method = getattr(client, name)
        params = inspect.signature(method).parameters
        expected = (*order, "correlation_tag")
        assert tuple(params) == expected
        assert all(params[key].default is inspect.Parameter.empty for key in order)
        assert params["correlation_tag"].default is None
        args = methods[name].args
        assert tuple(arg.arg for arg in args.args) == ("self", *expected)
        assert [ast.literal_eval(d) for d in args.defaults] == [None]
        with pytest.raises(TypeError):
            method(topic="topic", client_name="client")
        for client_name, flag, topic, tags in [
            ("client", SubscribeFlag.LocalDispatchOnly, "topic", ()),
            ("cli\0ent", SubscribeFlag.RequestConfirm, "topic", (17,)),
            ("client", SubscribeFlag.WaitForConfirm, "to\0pic", ()),
        ]:
            values = dict(client_name=client_name, flag=flag, topic=topic)
            assert method(*(values[key] for key in order), *tags) == ReturnCode.Fail


def test_removed_methods():
    for name in (
        "subscribe_on_behalf_of_client",
        "unsubscribe_on_behalf_of_client",
        "has_subscription_manager_capability",
    ):
        assert not hasattr(Client, name)
        assert name not in methods


def test_capabilities_match_stub():
    assert not Client().is_capable(SessionCapability.SubscriptionManager)
    declared = {
        node.targets[0].id: ast.literal_eval(node.value)
        for node in classes["SessionCapability"]
        if isinstance(node, ast.Assign)
    }
    assert {"SubscriptionManager", "AdAppAckFailed", "VarLenExtParam"} <= declared.keys()
    assert declared["SubscriptionManager"] == "SESSION_CAPABILITY_SUBSCRIPTION_MANAGER"
    for name, value in declared.items():
        capability = getattr(SessionCapability, name)
        assert capability.name == name
        assert capability.value == value


def test_event_correlation_tag():
    assert inspect.isdatadescriptor(Event.correlation_tag)
    getter = next(node for node in classes["Event"] if getattr(node, "name", None) == "correlation_tag")
    assert ast.dump(getter.returns) == ast.dump(ast.parse("Optional[int]", mode="eval").body)
