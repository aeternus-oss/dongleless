"""PyInstaller entry point: behaves exactly like `python -m dongleless`."""

import sys

# A static import: PyInstaller cannot follow a module named only in a string.
from dongleless.app import main

if __name__ == "__main__":
    sys.exit(main())
