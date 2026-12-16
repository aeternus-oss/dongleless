"""Entry point: `python -m dongleless`, and the script PyInstaller freezes."""

import sys

# Absolute, because a frozen build runs this file outside its package.
from dongleless.app import main

if __name__ == "__main__":
    sys.exit(main())
