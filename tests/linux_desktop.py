"""Run inside a private desktop session with pyatspi, D-Bus and GTK.

Usage: python3 tests/linux_desktop.py /path/to/droplink-app /path/to/droplink
"""
import argparse
import os
from pathlib import Path
import subprocess
import tempfile
import time

import pyatspi
from gi.repository import GLib


def descendants(node):
    yield node
    for child in node:
        if child is not None:
            yield from descendants(child)


def find_control(predicate, description):
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        try:
            for node in descendants(pyatspi.Registry.getDesktop(0)):
                if predicate(node):
                    return node
        except (GLib.Error, RuntimeError):
            # An accessibility object can disappear while navigating.
            pass
        time.sleep(0.1)
    raise AssertionError(f"Could not find {description}")


def text_of(node):
    if "Text" in node.get_interfaces():
        return node.queryText().getText(0, -1)
    return ""


def click(label):
    node = find_control(
        lambda n: n.name == label and "Action" in n.get_interfaces(),
        label,
    )
    assert node.queryAction().doAction(0), label


def smoke(app_path, cli_path, root):
    downloads = root / "downloads"
    config = root / "config"
    config.mkdir()
    downloads.mkdir()
    (config / "user-dirs.dirs").write_text(f'XDG_DOWNLOAD_DIR="{downloads}"\n')
    env = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_DATA_HOME=str(root / "data"))
    app = subprocess.Popen([app_path], env=env)
    try:
        find_control(lambda n: n.name == "My code" and n.getState().contains(pyatspi.STATE_ENABLED), "online receiver")
        click("Settings")
        find_control(lambda n: n.name == "Appearance" or "Appearance" in text_of(n), "appearance setting")
        click("Transfer")
        # The local window supplies the verified test peer even on a shared LAN.
        click("My code")
        code = text_of(find_control(lambda n: text_of(n).startswith("droplink:1/"), "connection code"))
        click("Close")
        source = root / "desktop-check.bin"
        source.write_bytes(os.urandom(512 * 1024))
        with subprocess.Popen([cli_path, "send", code, str(source)]) as sender:
            try:
                click("Accept")
                assert sender.wait(timeout=30) == 0
            finally:
                if sender.poll() is None:
                    sender.terminate()
        assert (downloads / "DropLink" / source.name).read_bytes() == source.read_bytes()
        click("History")
        find_control(lambda n: source.name in text_of(n), "verified file in history")
        print("Native receiver approval, byte comparison and history passed.")
    finally:
        app.terminate()
        app.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("cli", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        smoke(args.app.resolve(), args.cli.resolve(), Path(directory))
