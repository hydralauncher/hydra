# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright Los Broxas. Part of Hydra; licensed under the GPL because it runs inside Legendary's process. See NOTICE.md.
"""Keep Legendary's multiprocessing children on Hydra's private runtime."""
import os
import sys

sys.executable = os.path.join(os.path.dirname(sys.prefix), "python-runner")
