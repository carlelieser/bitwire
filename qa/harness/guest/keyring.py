#!/usr/bin/env python3
"""Leaves the session's login keyring made and unlocked, as a password login does (run in the guest).

Autologin starts the desktop without the password, so GNOME's Secret Service has no unlocked login keyring and
the app rightly refuses to keep a job's secrets. This asks the session's own gnome-keyring-daemon, over its
internal interface, to create the login keyring with the guest's login password or unlock it, makes it the
default, and stores and deletes one item to prove it takes writes. Prints the default collection's path.
usage: keyring.py <login password>
"""

import sys

from gi.repository import Gio, GLib

SERVICE = "/org/freedesktop/secrets"
SECRET = "org.freedesktop.Secret"
INTERNAL = "org.gnome.keyring.InternalUnsupportedGuiltRiddenInterface"
bus = Gio.bus_get_sync(Gio.BusType.SESSION)


def call(path, interface, method, args):
    return bus.call_sync("org.freedesktop.secrets", path, interface, method, args, None, 0, 10_000, None).unpack()


def collections():
    return call(SERVICE, "org.freedesktop.DBus.Properties", "Get", GLib.Variant("(ss)", (f"{SECRET}.Service", "Collections")))[0]


def login_collection(secret):
    current = call(SERVICE, f"{SECRET}.Service", "ReadAlias", GLib.Variant("(s)", ("default",)))[0]
    if current in collections():
        call(SERVICE, INTERNAL, "UnlockWithMasterPassword", GLib.Variant("(o(oayays))", (current, secret)))
        return current
    label = {f"{SECRET}.Collection.Label": GLib.Variant("s", "login")}
    return call(SERVICE, INTERNAL, "CreateWithMasterPassword", GLib.Variant("(a{sv}(oayays))", (label, secret)))[0]


def prove_writable(path, session):
    props = {f"{SECRET}.Item.Label": GLib.Variant("s", "qa keyring check"), f"{SECRET}.Item.Attributes": GLib.Variant("a{ss}", {"qa": "check"})}
    item, _prompt = call(path, f"{SECRET}.Collection", "CreateItem", GLib.Variant("(a{sv}(oayays)b)", (props, (session, b"", b"check", "text/plain"), True)))
    call(item, f"{SECRET}.Item", "Delete", None)


def main():
    _output, session = call(SERVICE, f"{SECRET}.Service", "OpenSession", GLib.Variant("(sv)", ("plain", GLib.Variant("s", ""))))
    secret = (session, b"", sys.argv[1].encode(), "text/plain")
    path = login_collection(secret)
    call(SERVICE, f"{SECRET}.Service", "SetAlias", GLib.Variant("(so)", ("default", path)))
    prove_writable(path, session)
    print(call(SERVICE, f"{SECRET}.Service", "ReadAlias", GLib.Variant("(s)", ("default",)))[0])


main()
