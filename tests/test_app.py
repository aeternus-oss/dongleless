import logging
import runpy
import sys
import threading
from inspect import signature
from pathlib import Path

import pytest

from dongleless import app, texts
from dongleless import inspect as connect_inspection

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
    tray, inspect = Calls(), Calls()

    assert app.main(argv, tray=tray, inspect=inspect) == 0
    assert tray.received == [()]
    assert inspect.received == []


def test_inspect_connect_runs_the_inspection_and_returns_its_exit_code():
    tray, inspect = Calls(), Calls(result=1)

    assert app.main(["inspect-connect"], tray=tray, inspect=inspect) == 1
    assert inspect.received == [()]
    assert tray.received == []


def test_the_real_commands_are_wired_by_default():
    parameters = signature(app.main).parameters

    assert list(parameters) == ["argv", "tray", "inspect"]
    assert parameters["tray"].default is app.start_tray
    assert parameters["inspect"].default is connect_inspection.main


@pytest.mark.parametrize(
    "argv",
    [
        ["setup"],
        ["setup", "install"],
        ["setup", "uninstall"],
        ["tray", "install"],
        ["bogus"],
        ["inspect-connect", "install"],
    ],
)
def test_a_wrong_command_line_is_refused(argv):
    tray, inspect = Calls(), Calls()

    with pytest.raises(SystemExit) as stopped:
        app.main(argv, tray=tray, inspect=inspect)

    assert stopped.value.code == 2
    assert tray.received == inspect.received == []


def test_the_entry_script_also_runs_outside_its_package_as_in_a_frozen_build(monkeypatch):
    monkeypatch.setattr(sys, "argv", ["Dongleless.exe", "setup", "install"])

    with pytest.raises(SystemExit) as stopped:
        runpy.run_path(str(ENTRY_SCRIPT), run_name="__main__")

    assert stopped.value.code == 2


def test_the_tray_knows_exactly_four_states():
    assert set(app.State.__args__) == {"ready", "waiting", "not_installed", "error"}
    assert set(app.ICON_COLORS) == set(app.State.__args__)


class FakeConnect:
    def __init__(self, state="ready", events=None):
        self.state = state
        self.events = [] if events is None else events

    def tick(self):
        self.events.append("tick")
        return self.state

    def close(self):
        self.events.append("close connect")


@pytest.mark.parametrize("connect_state", ["ready", "waiting", "not_installed", "error"])
def test_the_state_is_the_connect_state(connect_state):
    running = app.Dongleless(FakeConnect(connect_state))

    assert running.poll() == connect_state


def test_each_poll_ticks_connect_once():
    events = []
    running = app.Dongleless(FakeConnect(events=events))

    running.poll()
    running.poll()

    assert events == ["tick", "tick"]


def test_an_unexpected_failure_is_an_error_and_is_logged(caplog):
    class BrokenConnect(FakeConnect):
        def tick(self):
            raise OSError("debugger unavailable")

    running = app.Dongleless(BrokenConnect())

    assert running.poll() == "error"
    assert "debugger unavailable" in caplog.text


def test_shutting_down_closes_connect():
    events = []
    running = app.Dongleless(FakeConnect(events=events))
    running.poll()

    running.shutdown()

    assert events == ["tick", "close connect"]


class FakeTray:
    """Runs the watcher on the calling thread and records what the icon showed."""

    def __init__(self, tooltip, status, quit_label, on_quit):
        self.quit_label = quit_label
        self.quit = on_quit
        self.shown = [(None, tooltip, status)]
        self.stopped = False

    def set_state(self, color, tooltip, status):
        self.shown.append((color, tooltip, status))

    def stop(self):
        self.stopped = True

    def run(self, setup):
        setup(self)


class Trays:
    def __init__(self):
        self.created = []

    def __call__(self, *arguments):
        self.created.append(FakeTray(*arguments))
        return self.created[-1]


class ScriptedProgram:
    """Reports the given states in turn, then lets the user pick Quit."""

    def __init__(self, trays, *states):
        self.trays = trays
        self.states = list(states)
        self.shut_down = False

    def poll(self):
        state = self.states.pop(0)
        if not self.states:
            self.trays.created[0].quit()
        return state

    def shutdown(self):
        assert not self.trays.created[0].stopped
        self.shut_down = True


def test_the_tray_icon_shows_each_change_of_state_and_quit_shuts_down():
    trays = Trays()
    words = texts.load("en")
    program = ScriptedProgram(trays, "waiting", "ready", "ready")

    app.run_tray(program, words, trays, threading.Event(), poll_seconds=0)

    [shown] = trays.created
    assert shown.shown[1:] == [
        ("#e0a100", words["waiting"], words["waiting"]),
        ("#2e9e44", words["ready"], words["ready"]),
    ]
    assert program.shut_down
    assert shown.stopped


def test_quit_is_labelled_in_the_chosen_language():
    trays = Trays()

    app.run_tray(ScriptedProgram(trays, "ready"), texts.load("es"), trays, threading.Event(), poll_seconds=0)

    assert trays.created[0].quit_label == "Salir"


def test_the_icon_is_removed_even_when_shutting_down_fails():
    trays = Trays()
    program = ScriptedProgram(trays, "ready")

    def fail():
        raise OSError("cannot close")

    program.shutdown = fail

    with pytest.raises(OSError):
        app.run_tray(program, texts.load("en"), trays, threading.Event(), poll_seconds=0)

    assert trays.created[0].stopped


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

    app.run_tray(QuitMidCheck(), texts.load("en"), Trays(), stop, poll_seconds=0)

    assert events == ["check finished", "shut down"]
