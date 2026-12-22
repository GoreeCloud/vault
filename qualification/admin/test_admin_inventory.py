# SPDX-License-Identifier: GPL-3.0-only
"""Synthetic admin inventory qualification; no service connections or secrets."""
from collections import Counter
from dataclasses import dataclass
from enum import Enum
import unittest


class ServiceKind(Enum):
    IDENTITY = "identity"
    APPLICATION = "application"
    INFRASTRUCTURE = "infrastructure"


class Readiness(Enum):
    NOT_ENROLLED = "not-enrolled"
    CONTRACT_UNVERIFIED = "contract-unverified"
    SYNTHETIC_ONLY = "synthetic-only"


class Health(Enum):
    UNKNOWN = "unknown"
    REVIEW_DUE = "review-due"
    REVIEWED = "reviewed"


@dataclass(frozen=True, slots=True)
class SyntheticEntry:
    fixture_id: int
    kind: ServiceKind
    readiness: Readiness
    health: Health

    def __post_init__(self):
        if type(self.fixture_id) is not int or not 1 <= self.fixture_id <= 256:
            raise ValueError("invalid synthetic fixture ID")
        if type(self.kind) is not ServiceKind:
            raise ValueError("invalid service class")
        if type(self.readiness) is not Readiness:
            raise ValueError("invalid readiness")
        if type(self.health) is not Health:
            raise ValueError("invalid health")
        if self.readiness is not Readiness.SYNTHETIC_ONLY and self.health is not Health.UNKNOWN:
            raise ValueError("unverified health")


@dataclass(frozen=True, slots=True)
class InventorySummary:
    total: int
    not_enrolled: int
    contract_unverified: int
    synthetic_only: int
    review_due: int
    health_unknown: int
    reviewed: int


def summarize(entries: tuple[SyntheticEntry, ...]) -> InventorySummary:
    """Return counts only; never indicates permission, availability, or live readiness."""
    if type(entries) is not tuple or len(entries) > 256:
        raise ValueError("invalid inventory")
    seen = set()
    readiness = Counter()
    health = Counter()
    for row in entries:
        if type(row) is not SyntheticEntry or row.fixture_id in seen:
            raise ValueError("invalid or duplicate entry")
        seen.add(row.fixture_id)
        readiness[row.readiness] += 1
        health[row.health] += 1
    return InventorySummary(
        len(entries), readiness[Readiness.NOT_ENROLLED],
        readiness[Readiness.CONTRACT_UNVERIFIED],
        readiness[Readiness.SYNTHETIC_ONLY], health[Health.REVIEW_DUE],
        health[Health.UNKNOWN], health[Health.REVIEWED],
    )



def render_summary(entries: tuple[SyntheticEntry, ...]) -> str:
    """Read-only, accessible plain-text preview; never accepts arbitrary labels."""
    summary = summarize(entries)
    return "\n".join((
        "Vault Admin — synthetic inventory only",
        "No live service status or credential actions.",
        f"Total fixtures: {summary.total}",
        f"Not enrolled: {summary.not_enrolled}",
        f"Contract unverified: {summary.contract_unverified}",
        f"Synthetic only: {summary.synthetic_only}",
        f"Review due (fixture): {summary.review_due}",
        f"Reviewed (fixture): {summary.reviewed}",
        f"Health unknown: {summary.health_unknown}",
    ))


class AdminInventoryTests(unittest.TestCase):
    def entry(self, fixture_id=1, readiness=Readiness.SYNTHETIC_ONLY,
              health=Health.REVIEW_DUE):
        return SyntheticEntry(fixture_id, ServiceKind.APPLICATION, readiness, health)

    def test_empty(self):
        self.assertEqual(summarize(()), InventorySummary(0, 0, 0, 0, 0, 0, 0))

    def test_mixed_readiness(self):
        entries = (self.entry(1), self.entry(2, Readiness.NOT_ENROLLED, Health.UNKNOWN),
                   self.entry(3, Readiness.CONTRACT_UNVERIFIED, Health.UNKNOWN))
        self.assertEqual(summarize(entries), InventorySummary(3, 1, 1, 1, 1, 2, 0))

    def test_duplicate(self):
        with self.assertRaises(ValueError):
            summarize((self.entry(), self.entry()))

    def test_bad_ids(self):
        for bad in (0, 257, -1, True, "sample"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                self.entry(bad)

    def test_unverified_health(self):
        for readiness in (Readiness.NOT_ENROLLED, Readiness.CONTRACT_UNVERIFIED):
            with self.subTest(readiness=readiness), self.assertRaises(ValueError):
                self.entry(readiness=readiness)

    def test_invalid_types(self):
        with self.assertRaises(ValueError):
            SyntheticEntry(1, "application", Readiness.SYNTHETIC_ONLY, Health.UNKNOWN)
        with self.assertRaises(ValueError):
            self.entry(readiness="live")
        with self.assertRaises(ValueError):
            self.entry(health="healthy")
        with self.assertRaises(ValueError):
            summarize(({},))
        with self.assertRaises(ValueError):
            summarize([])

    def test_bound(self):
        self.assertEqual(summarize(tuple(self.entry(i) for i in range(1, 257))).total, 256)
        with self.assertRaises(ValueError):
            summarize((self.entry(),) * 257)

    def test_projection(self):
        from dataclasses import fields
        self.assertEqual({f.name for f in fields(SyntheticEntry)},
                         {"fixture_id", "kind", "readiness", "health"})
        self.assertEqual({f.name for f in fields(InventorySummary)},
                         {"total", "not_enrolled", "contract_unverified",
                          "synthetic_only", "review_due", "health_unknown", "reviewed"})
        self.assertNotIn("LIVE", Readiness.__members__)


    def test_health_partition(self):
        rows = (self.entry(1, health=Health.REVIEWED),
                self.entry(2, health=Health.REVIEW_DUE),
                self.entry(3, health=Health.UNKNOWN),
                self.entry(4, Readiness.NOT_ENROLLED, Health.UNKNOWN))
        summary = summarize(rows)
        self.assertEqual(summary.reviewed, 1)
        self.assertEqual(summary.review_due + summary.reviewed + summary.health_unknown,
                         summary.total)
        self.assertEqual(summary.not_enrolled + summary.contract_unverified +
                         summary.synthetic_only, summary.total)

    def test_preview_empty(self):
        self.assertEqual(render_summary(()), "\n".join((
            "Vault Admin — synthetic inventory only",
            "No live service status or credential actions.",
            "Total fixtures: 0", "Not enrolled: 0", "Contract unverified: 0",
            "Synthetic only: 0", "Review due (fixture): 0",
            "Reviewed (fixture): 0", "Health unknown: 0",
        )))

    def test_preview_aggregate_only(self):
        rows = (self.entry(197, health=Health.REVIEWED),
                self.entry(241, Readiness.CONTRACT_UNVERIFIED, Health.UNKNOWN))
        preview = render_summary(rows)
        self.assertIn("Reviewed (fixture): 1", preview)
        self.assertIn("Health unknown: 1", preview)
        self.assertNotIn("197", preview)
        self.assertNotIn("241", preview)
        self.assertEqual(preview, render_summary(tuple(reversed(rows))))

    def test_preview_invalid_input(self):
        for rows in ((self.entry(), self.entry()), ({"id": 1},), []):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                render_summary(rows)


if __name__ == "__main__":
    unittest.main(verbosity=2)
