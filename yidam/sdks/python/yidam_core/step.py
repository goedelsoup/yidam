"""The step contract: the names ``yidam run`` hands a step, and what each one holds.

A step is invoked standing in its input tree, with four names always set and two set only when
its ``reads`` cover what they describe. This module is that contract as a type, so a consumer
that launches, inspects or customizes a step reads it the way the CLI writes it.

It reads no environment. ``read_step_contract`` is handed a lookup: ``os.environ.get`` at the
edge, or a runner's own mapping's ``get``. Nothing here creates a directory either.

A calculator imports the prelude kit, not this. Its input state is the digest of what its
``reads`` admit, and an installed package is outside it (RFC-0056 §2.4). The kit and this
module refuse a missing name in the same words.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable, Optional

from ._text import WHITE_SPACE

IN = "YIDAM_IN"
OUT = "YIDAM_OUT"
STEP = "YIDAM_STEP"
INPUT_COMMIT = "YIDAM_INPUT_COMMIT"
GRAPH = "YIDAM_GRAPH"
TABLES = "YIDAM_TABLES"

#: Every name in the contract: the four always set, then the two that may be absent.
NAMES = (IN, OUT, STEP, INPUT_COMMIT, GRAPH, TABLES)

#: Where a calculator writes, under ``OUT``.
COMPUTED = ".yidam/computed"

_WHAT = {IN: "input tree", OUT: "output tree", STEP: "step name", INPUT_COMMIT: "input commit"}


class MissingName(ValueError):
    """A name the contract always sets, found unset or blank."""

    def __init__(self, name: str):
        self.name = name
        super().__init__(
            "no %s: $%s is unset. Is this step running under `yidam run`?" % (_WHAT[name], name)
        )


@dataclass
class StepContract:
    """The contract as one step was handed it."""

    input_dir: str
    output_dir: str
    step: str
    input_commit: str
    graph: Optional[str]
    tables: Optional[str]

    def computed_dir(self) -> str:
        """``COMPUTED`` under the output tree, joined with ``/``. Nothing is created."""
        return "%s/%s" % (self.output_dir.rstrip("/"), COMPUTED)

    def to_json(self) -> dict:
        """The JSON form the parity fixtures compare."""
        return {
            "input_dir": self.input_dir,
            "output_dir": self.output_dir,
            "step": self.step,
            "input_commit": self.input_commit,
            "graph": self.graph,
            "tables": self.tables,
            "computed_dir": self.computed_dir(),
        }


def _present(value: Optional[str]) -> Optional[str]:
    # Blank is Rust's `char::is_whitespace`, not `str.strip()`'s default.
    return value if value is not None and value.strip(WHITE_SPACE) else None


def read_step_contract(lookup: Callable[[str], Optional[str]]) -> StepContract:
    """Read the contract through ``lookup``.

    The first of the four always-set names that is unset or blank, in ``NAMES`` order, raises
    ``MissingName``. A blank ``GRAPH`` or ``TABLES`` is absent. Every value is kept as it was set.
    """

    def required(name: str) -> str:
        value = _present(lookup(name))
        if value is None:
            raise MissingName(name)
        return value

    return StepContract(
        input_dir=required(IN),
        output_dir=required(OUT),
        step=required(STEP),
        input_commit=required(INPUT_COMMIT),
        graph=_present(lookup(GRAPH)),
        tables=_present(lookup(TABLES)),
    )
