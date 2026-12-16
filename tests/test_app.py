import logging
import runpy
import sys
import threading
from pathlib import Path

import pytest

from dongleless import app, texts
from dongleless.ports import PortPair

ENTRY_SCRIPT = Path(app.__file__).with_name("__main__.py")


class Calls:
    def __init__(self, result=0):
        self.result = result
        self.received = []

    def __call__(self, *args):
        self.received.append(args)
        return self.result


@pytest.mark.parametrize("argv", [[], ["tray"]])
def test_the_tray_is_the_default_command(argv):
    tray, setup = Calls(), Calls()

    assert app.main(argv, tray=tray, setup=setup) == 0
    assert tray.received == [()]
    assert setup.received == []


@pytest.mark.parametrize("action", ["install", "uninstall"])
def test_setup_delegates_to_the_port_setup_and_returns_its_exit_code(action):
    tray, setup = Calls(), Calls(result=3)

    assert app.main(["setup", action], tray=tray, setup=setup) == 3
    assert setup.received == [([action],)]
    assert tray.received == []


@pytest.mark.parametrize("argv", [["setup"], ["tray", "install"], ["bogus"], ["setup", "bogus"]])
def test_a_wrong_command_line_is_refused(argv):
    tray, setup = Calls(), Calls()

    with pytest.raises(SystemExit) as stopped:
        app.main(argv, tray=tray, setup=setup)

    assert stopped.value.code == 2
    assert tray.received == setup.received == []


def test_the_entry_script_also_runs_outside_its_package_as_in_a_frozen_build(monkeypatch):
    monkeypatch.setattr(sys, "argv", ["Dongleless.exe", "setup", "bogus"])

    with pytest.raises(SystemExit) as stopped:
        runpy.run_path(str(ENTRY_SCRIPT), run_name="__main__")

    assert stopped.value.code == 2


class FakeConnect:
    def __init__(self, state="ready", events=None):
        self.state = state
        self.events = [] if events is None else events

    def tick(self):
        self.events.append("tick")
        return self.state

    def close(self):
        self.events.append("close connect")


class FakeServe:
    """Stands in for dongle.serve: keeps running until told to stop."""

    def __init__(self, events=None, fails=False):
        self.events = [] if events is None else events
        self.fails = fails
        self.ports = []
        self.started = threading.Event()

    def __call__(self, port_name, stop):
        self.ports.append(port_name)
        self.started.set()
        if not self.fails:
            stop.wait(5)
            self.events.append(f"stop serving {port_name}")


def supervisor(connect=None, status="ok", serve=None):
    return app.Dongleless(
        connect=connect or FakeConnect(),
        port_status=lambda: status,
        load_pair=lambda: PortPair("COM10", "COM11"),
        serve=serve or FakeServe(),
    )


@pytest.mark.parametrize("connect_state", ["ready", "waiting", "not_installed", "error"])
def test_with_working_ports_the_state_is_the_connect_state(connect_state):
    running = supervisor(connect=FakeConnect(connect_state))

    assert running.poll() == connect_state
    running.shutdown()


@pytest.mark.parametrize("status", ["blocked", "missing"])
def test_a_port_problem_outranks_the_connect_state(status):
    running = supervisor(status=status)

    assert running.poll() == status
    running.shutdown()


def test_the_fake_dongle_serves_the_program_side_of_the_pair_once():
    serve = FakeServe()
    running = supervisor(serve=serve)

    running.poll()
    running.poll()
    running.shutdown()

    assert serve.ports == ["COM11"]


def test_nothing_is_served_until_a_pair_is_recorded():
    serve = FakeServe()
    pairs = [None, PortPair("COM10", "COM11")]
    running = app.Dongleless(FakeConnect(), lambda: "ok", lambda: pairs.pop(0), serve)

    running.poll()
    assert serve.ports == []
    running.poll()
    running.shutdown()

    assert serve.ports == ["COM11"]


def test_a_new_pair_moves_the_fake_dongle_to_its_port():
    serve = FakeServe()
    pairs = [PortPair("COM10", "COM11"), PortPair("COM12", "COM13")]
    running = app.Dongleless(FakeConnect(), lambda: "ok", lambda: pairs.pop(0), serve)

    running.poll()
    running.poll()
    running.shutdown()

    assert serve.ports == ["COM11", "COM13"]
    assert serve.events == ["stop serving COM11", "stop serving COM13"]


def test_a_dead_fake_dongle_is_an_error():
    serve = FakeServe(fails=True)
    running = supervisor(serve=serve)

    running.poll()
    serve.started.wait(5)
    running.join_server(5)

    assert running.poll() == "error"


def test_an_unexpected_failure_is_an_error_and_is_logged(caplog):
    def broken_status():
        raise OSError("registry unavailable")

    running = app.Dongleless(FakeConnect(), broken_status, lambda: None, FakeServe())

    assert running.poll() == "error"
    assert "registry unavailable" in caplog.text


def test_shutting_down_closes_connect_before_the_fake_dongle():
    events = []
    running = supervisor(connect=FakeConnect(events=events), serve=FakeServe(events=events))
    running.poll()

    running.shutdown()

    assert events == ["tick", "close connect", "stop serving COM11"]


STATES = ["ready", "waiting", "not_installed", "blocked", "missing", "error"]
WINDOWS_TOOLTIP_LIMIT = 127
SPANISH_MEXICO, SPANISH_SPAIN, ENGLISH_US, FRENCH = 0x080A, 0x0C0A, 0x0409, 0x040C


@pytest.mark.parametrize(
    ("language_id", "quit_label"),
    [(SPANISH_MEXICO, "Salir"), (SPANISH_SPAIN, "Salir"), (ENGLISH_US, "Quit"), (FRENCH, "Quit")],
)
def test_the_texts_follow_the_windows_display_language(language_id, quit_label):
    assert texts.for_language(language_id)["quit"] == quit_label


@pytest.mark.parametrize("language_id", [ENGLISH_US, SPANISH_MEXICO])
def test_every_state_has_its_own_sentence_that_fits_the_tooltip(language_id):
    words = texts.for_language(language_id)
    sentences = [words[state] for state in STATES]

    assert len(set(sentences)) == len(STATES)
    assert all(0 < len(sentence) <= WINDOWS_TOOLTIP_LIMIT for sentence in sentences)


@pytest.mark.parametrize("language_id", [ENGLISH_US, SPANISH_MEXICO])
def test_the_blocked_driver_text_never_suggests_weakening_windows(language_id):
    sentence = texts.for_language(language_id)["blocked"].casefold()

    assert "com0com" in sentence
    for forbidden in ("secure boot", "arranque seguro", "test sign", "testsigning", "prueba"):
        assert forbidden not in sentence


class FakeMenuItem:
    def __init__(self, text, action, enabled=True):
        self._text = text
        self.action = action
        self.enabled = enabled

    @property
    def text(self):
        return self._text(self) if callable(self._text) else self._text


class FakeIcon:
    def __init__(self, name, icon, title, menu):
        self.icon, self.title, self.menu = icon, title, menu
        self.visible = False
        self.menu_updates = 0
        self.stopped = False

    def update_menu(self):
        self.menu_updates += 1

    def stop(self):
        self.stopped = True

    def run(self, setup):
        setup(self)


class FakePystray:
    MenuItem = FakeMenuItem

    def __init__(self):
        self.icons = []

    def Menu(self, *items):
        return items

    def Icon(self, *arguments):
        self.icons.append(FakeIcon(*arguments))
        return self.icons[-1]


class ScriptedProgram:
    """Reports the given states in turn, then lets the user pick Quit."""

    def __init__(self, pystray, *states):
        self.pystray = pystray
        self.states = list(states)
        self.seen = []
        self.shut_down = False

    def poll(self):
        state = self.states.pop(0)
        if not self.states:
            _status, quit_item = self.pystray.icons[0].menu
            quit_item.action(self.pystray.icons[0], quit_item)
        return state

    def shutdown(self):
        icon = self.pystray.icons[0]
        status, _ = icon.menu
        self.seen.append((icon.visible, icon.icon, icon.title, status.text, status.enabled))
        self.shut_down = True


def test_the_tray_icon_shows_the_state_and_quit_shuts_down():
    pystray = FakePystray()
    words = texts.for_language(ENGLISH_US)
    program = ScriptedProgram(pystray, "waiting", "ready")

    app.run_tray(program, words, pystray, lambda state: f"{state} image", threading.Event(), poll_seconds=0)

    assert program.seen == [(True, "ready image", words["ready"], words["ready"], False)]
    assert pystray.icons[0].menu_updates == 1
    assert pystray.icons[0].stopped


def test_quit_is_labelled_in_the_chosen_language():
    pystray = FakePystray()

    app.run_tray(
        ScriptedProgram(pystray, "ready"),
        texts.for_language(SPANISH_MEXICO),
        pystray,
        str,
        threading.Event(),
        poll_seconds=0,
    )

    assert pystray.icons[0].menu[1].text == "Salir"


def test_the_icon_is_removed_even_when_shutting_down_fails():
    pystray = FakePystray()
    program = ScriptedProgram(pystray, "ready")

    def fail():
        raise OSError("cannot close")

    program.shutdown = fail

    with pytest.raises(OSError):
        app.run_tray(program, texts.for_language(ENGLISH_US), pystray, str, threading.Event(), poll_seconds=0)

    assert pystray.icons[0].stopped


class FakeKernel32:
    def __init__(self, handle=42):
        self.names = []

        # A function, unlike a method, accepts the restype that ctypes callers set.
        def create_mutex(security, initially_owned, name):
            self.names.append(name)
            return handle

        self.CreateMutexW = create_mutex


ERROR_ALREADY_EXISTS = 183


@pytest.mark.parametrize(("last_error", "first"), [(0, True), (ERROR_ALREADY_EXISTS, False)])
def test_only_the_first_instance_of_the_session_claims_it(last_error, first):
    kernel32 = FakeKernel32()

    assert app.claim_single_instance(kernel32, lambda: last_error) is first
    assert kernel32.names == ["Local\\Dongleless"]


def test_a_mutex_that_cannot_be_created_is_reported():
    with pytest.raises(OSError):
        app.claim_single_instance(FakeKernel32(handle=None), lambda: 5)


def test_a_second_instance_exits_without_doing_anything():
    assert app.start_tray(claim=lambda: False) == 0


def test_the_log_goes_to_the_users_folder_even_with_non_ascii_names(tmp_path):
    folder = tmp_path / "José Núñez" / "AppData Local"

    handler = app.log_handler(folder)
    handler.emit(logging.makeLogRecord({"msg": "señal"}))
    handler.close()

    assert "señal" in (folder / "Dongleless" / "dongleless.log").read_text(encoding="utf-8")


def test_without_a_writable_folder_the_log_falls_back_to_the_console(tmp_path):
    blocker = tmp_path / "file"
    blocker.write_text("")

    assert type(app.log_handler(blocker)) is logging.StreamHandler
    assert type(app.log_handler(None)) is logging.StreamHandler


def test_quit_during_a_check_waits_for_it_before_shutting_down():
    events = []
    stop = threading.Event()

    class QuitMidCheck:
        def poll(self):
            stop.set()
            events.append("check finished")
            return "ready"

        def shutdown(self):
            events.append("shut down")

    app.run_tray(QuitMidCheck(), texts.for_language(ENGLISH_US), FakePystray(), str, stop, poll_seconds=0)

    assert events == ["check finished", "shut down"]
