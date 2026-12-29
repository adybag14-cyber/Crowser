"""Enter the upstream runner from the root of a WPT source tree."""
import os
import sys

sys.path.insert(0, os.getcwd())
import tools.localpaths  # noqa: E402,F401
from wptrunner.wptrunner import main  # noqa: E402


if __name__ == "__main__":
    sys.exit(main())
