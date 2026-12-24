"""Provedor StatusNotifierItem (SNI) via D-Bus para KDE Plasma.

O pystray depende de AppIndicator3/GtkStatusIcon, que não registra item na
bandeja do Plasma. Este módulo publica um item SNI direto no barramento de
sessão, com ícone e menu de contexto (dbusmenu), usando apenas PyGObject —
que já é dependência do projeto para o backend do pystray.

A API (`run`/`stop`) é compatível com a de `pystray.Icon`, para `tray.py`
poder alternar entre os dois sem ramificar o fluxo principal.
"""
from __future__ import annotations

import os

import gi  # type: ignore[reportMissingImports]

gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Gio, GLib  # type: ignore[reportAttributeAccessIssue, reportMissingImports]  # noqa: E402

SNI_IFACE = "org.kde.StatusNotifierItem"
MENU_IFACE = "com.canonical.dbusmenu"
WATCHER_NAME = "org.kde.StatusNotifierWatcher"
WATCHER_PATH = "/StatusNotifierWatcher"
ITEM_PATH = "/StatusNotifierItem"
MENU_PATH = "/Menu"

_NODE_XML = f"""
<node>
  <interface name="{SNI_IFACE}">
    <property name="Id" type="s" access="read"/>
    <property name="Category" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconThemePath" type="s" access="read"/>
    <property name="IconPixmap" type="a(iiay)" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="ToolTip" type="(sia(iiay)s)" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <signal name="NewIcon"/>
    <signal name="NewStatus"><arg type="s" name="status"/></signal>
  </interface>
  <interface name="{MENU_IFACE}">
    <method name="GetLayout">
      <arg type="i" name="parent" direction="in"/>
      <arg type="i" name="depth" direction="in"/>
      <arg type="as" name="names" direction="in"/>
      <arg type="u" name="revision" direction="out"/>
      <arg type="(ia{{sv}}av)" name="layout" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg type="ai" name="ids" direction="in"/>
      <arg type="as" name="names" direction="in"/>
      <arg type="a(ia{{sv}})" name="properties" direction="out"/>
    </method>
    <method name="GetProperty">
      <arg type="i" name="id" direction="in"/>
      <arg type="s" name="name" direction="in"/>
      <arg type="v" name="value" direction="out"/>
    </method>
    <method name="Event">
      <arg type="i" name="id" direction="in"/>
      <arg type="s" name="type" direction="in"/>
      <arg type="v" name="data" direction="in"/>
      <arg type="u" name="timestamp" direction="in"/>
    </method>
    <method name="AboutToShow">
      <arg type="i" name="id" direction="in"/>
      <arg type="b" name="needUpdate" direction="out"/>
    </method>
    <signal name="LayoutUpdated"><arg type="u" name="revision"/></signal>
  </interface>
</node>
"""


def disponivel() -> bool:
    """True se há um StatusNotifierWatcher (bandeja do Plasma) no barramento."""
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        proxy = Gio.DBusProxy.new_sync(
            bus,
            Gio.DBusProxyFlags.DO_NOT_AUTO_START,
            None,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            None,
        )
        names = proxy.call_sync(
            "ListNames", None, Gio.DBusCallFlags.NONE, 2000, None
        ).unpack()[0]
        return WATCHER_NAME in names
    except Exception:
        return False


def _pixmap(image) -> list[tuple[int, int, list[int]]]:
    """Converte uma imagem PIL em ARGB32 little-endian para o SNI."""
    rgba = image.convert("RGBA")
    if max(rgba.size) > 32:
        rgba = rgba.resize((32, 32))
    width, height = rgba.size
    data: list[int] = []
    for r, g, b, a in rgba.getdata():
        data.extend((b, g, r, a))  # Format_ARGB32 em x86 little-endian
    return [(width, height, data)]


class SniIcon:
    """Ícone de bandeja SNI com menu de contexto, no estilo pystray.Icon."""

    def __init__(self, title: str, image, items: list[tuple[str, object]]):
        self._title = title
        self._pixmap = _pixmap(image)
        self._items = list(items)
        self._bus_name = f"org.kde.StatusNotifierItem-{os.getpid()}-1"
        self._bus: Gio.DBusConnection | None = None
        self._owner_id: int | None = None
        self._regs: list[int] = []
        self._loop: GLib.MainLoop | None = None

    # ---------------------------------------------------------------- D-Bus
    def _on_bus_acquired(self, bus: Gio.DBusConnection, _name: str) -> None:
        self._bus = bus
        node = Gio.DBusNodeInfo.new_for_xml(_NODE_XML)
        item_iface = next(i for i in node.interfaces if i.name == SNI_IFACE)
        menu_iface = next(i for i in node.interfaces if i.name == MENU_IFACE)
        self._regs.append(
            bus.register_object(ITEM_PATH, item_iface, self._sni_call, self._sni_prop, None)
        )
        self._regs.append(
            bus.register_object(MENU_PATH, menu_iface, self._menu_call, None, None)
        )
        # Registrar após o MainLoop girar: o watcher pode ainda estar
        # inicializando no instante em que o nome é adquirido.
        GLib.timeout_add(250, self._register)

    def _register(self) -> bool:
        bus = self._bus
        if bus is None:
            return True
        try:
            bus.call_sync(
                WATCHER_NAME,
                WATCHER_PATH,
                WATCHER_NAME,
                "RegisterStatusNotifierItem",
                GLib.Variant("(s)", (self._bus_name,)),
                None,
                Gio.DBusCallFlags.NONE,
                3000,
                None,
            )
            bus.emit_signal(None, ITEM_PATH, SNI_IFACE, "NewIcon", None)
            bus.emit_signal(None, ITEM_PATH, SNI_IFACE, "NewStatus", GLib.Variant("(s)", ("Active",)))
            bus.emit_signal(None, MENU_PATH, MENU_IFACE, "LayoutUpdated", GLib.Variant("(u)", (1,)))
        except Exception as exc:
            print(f"GithubRepo-sync: falha ao registrar ícone na bandeja: {exc}", flush=True)
            return True  # tenta de novo
        return False  # registrado: não agenda outra tentativa

    def _sni_prop(self, _bus, _sender, _path, iface, prop):
        if iface != SNI_IFACE:
            return None
        if prop == "Id":
            return GLib.Variant("s", "GithubRepo-sync")
        if prop == "Category":
            return GLib.Variant("s", "ApplicationStatus")
        if prop == "Status":
            return GLib.Variant("s", "Active")
        if prop == "IconName":
            return GLib.Variant("s", "")
        if prop == "IconThemePath":
            return GLib.Variant("s", "")
        if prop == "IconPixmap":
            return GLib.Variant("a(iiay)", self._pixmap)
        if prop == "Title":
            return GLib.Variant("s", self._title)
        if prop == "ToolTip":
            return GLib.Variant(
                "(sia(iiay)s)", (self._title, 0, self._pixmap, self._title)
            )
        if prop == "Menu":
            return GLib.Variant("o", MENU_PATH)
        return None

    def _sni_call(self, _bus, _sender, _path, iface, method, params, invocation):
        if invocation is not None:
            invocation.return_value(None)

    def _item_props(self, index: int) -> dict:
        label, _callback = self._items[index]
        return {
            "label": GLib.Variant("s", label),
            "type": GLib.Variant("s", "standard"),
            "enabled": GLib.Variant("b", True),
        }

    def _layout(self) -> tuple:
        children = []
        for index in range(len(self._items)):
            children.append(
                GLib.Variant("(ia{sv}av)", (index + 1, self._item_props(index), []))
            )
        return (0, {}, children)

    def _menu_call(self, _bus, _sender, _path, iface, method, params, invocation):
        if method == "GetLayout":
            invocation.return_value(GLib.Variant("(u(ia{sv}av))", (1, self._layout())))
        elif method == "GetGroupProperties":
            ids = params.unpack()[0]
            result = []
            for item_id in ids:
                if 1 <= item_id <= len(self._items):
                    result.append((item_id, self._item_props(item_id - 1)))
            invocation.return_value(GLib.Variant("a(ia{sv})", result))
        elif method == "GetProperty":
            item_id, name = params.unpack()
            value = self._item_props(item_id - 1).get(name) if 1 <= item_id <= len(self._items) else None
            invocation.return_value(GLib.Variant("(v)", (value,)))
        elif method == "AboutToShow":
            invocation.return_value(GLib.Variant("(b)", (False,)))
        elif method == "Event":
            item_id, event_type, _data, _timestamp = params.unpack()
            invocation.return_value(None)
            if event_type == "clicked" and 1 <= item_id <= len(self._items):
                callback = self._items[item_id - 1][1]
                if callable(callback):
                    callback()
        else:
            invocation.return_error(
                GLib.quark_to_string(Gio.dbus_error_quark()), 1, f"método desconhecido: {method}"
            )

    # ------------------------------------------------------------ ciclo de vida
    def run(self) -> None:
        self._owner_id = Gio.bus_own_name(
            Gio.BusType.SESSION,
            self._bus_name,
            Gio.BusNameOwnerFlags.NONE,
            self._on_bus_acquired,
            None,
            None,
        )
        loop = GLib.MainLoop()
        self._loop = loop
        try:
            loop.run()
        except KeyboardInterrupt:
            pass

    def stop(self) -> None:
        if self._loop is not None:
            self._loop.quit()
        if self._owner_id is not None:
            Gio.bus_unown_name(self._owner_id)
            self._owner_id = None
