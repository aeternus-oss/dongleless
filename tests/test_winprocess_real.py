import os
import subprocess
import sys

import pytest

from dongleless.winprocess import WindowsProcessApi

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="calls the real Win32 API")


def test_reads_this_process():
    api = WindowsProcessApi()

    names = {process.pid: process.name for process in api.list_processes()}
    image = api.image_path(os.getpid())

    assert os.getpid() in names
    assert image is not None
    assert os.path.basename(image).lower() == names[os.getpid()].lower()
    assert api.command_line(os.getpid())


def test_kills_and_waits_for_a_child():
    api = WindowsProcessApi()
    # A venv's python.exe is a launcher; the base interpreter is a single process.
    executable = getattr(sys, "_base_executable", sys.executable)
    child = subprocess.Popen([executable, "-c", "import time; time.sleep(60)"])
    try:
        assert api.kill(child.pid)
        assert api.wait_gone([child.pid], 10) == []
    finally:
        child.kill()
        child.wait()
