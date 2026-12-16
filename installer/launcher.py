"""PyInstaller entry point: behaves exactly like `python -m dongleless`."""

import runpy

if __name__ == "__main__":
    runpy.run_module("dongleless", run_name="__main__", alter_sys=True)
