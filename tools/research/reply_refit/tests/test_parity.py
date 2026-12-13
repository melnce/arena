"""Pytest entry for the reply-refit parity / round-trip tests (also in py/tests)."""

from __future__ import annotations

import sys
from pathlib import Path

_PY_TESTS = Path(__file__).resolve().parents[4] / "py" / "tests"
if str(_PY_TESTS) not in sys.path:
    sys.path.insert(0, str(_PY_TESTS))

from test_reply_refit import (  # noqa: E402,F401
    test_committed_refit_matches_v59_shapes,
    test_export_then_oorder_path_roundtrip,
    test_set_key_replaces_h0_nodes_prefix,
    test_v59_parity_on_review_afterstates,
)
