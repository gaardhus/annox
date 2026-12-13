# annox specification

**Working draft 0.2.** The rules on `main` can change between releases, including in incompatible ways. See [Status](#status) before implementing against this draft.

| # | Section | Status |
|---|---------|--------|
| 1 | [Overview](01-overview.md) | draft |
| 2 | [Data model](02-data-model.md) | draft |
| 3 | [Anchoring](03-anchoring.md) | draft |
| 4 | [Suggestions](04-suggestions.md) | draft |
| 5 | [Storage](05-storage.md) | draft |
| 6 | [Protocol](06-protocol.md) | draft |
| 7 | [Sync](07-sync.md) | draft |

The [design decisions](decisions.md) record the reasoning behind each design choice, and the [changelog](CHANGELOG.md) what changed between versions.

Conformance test vectors are in [tests/](tests/). [`anchoring.json`](tests/anchoring.json) covers anchor resolution (§3.7), [`suggestions.json`](tests/suggestions.json) covers suggestion applicability and application (§4), [`replay.json`](tests/replay.json) covers deriving annotation state from events (§2.5), and [`storage.json`](tests/storage.json) covers loading documents from a workspace, including renames, duplicates, and local-only annotations (§5).

## Status

All seven sections have a reference implementation. We're still learning from day-to-day use. If experience exposes a problem with the format, protocol or a design decision, we can revisit it even when the implementation already ships. The [decision log](decisions.md) records why we chose a rule and when a later decision supersedes it.

The version number alone doesn't identify the exact rules on `main`. To see what has changed since the last snapshot, check **Unreleased** in the [spec changelog](CHANGELOG.md) and any numbered draft awaiting its tag. A change can ship in annox while it is still unreleased in the spec.

For a reproducible baseline, pin the spec and its test vectors to the same Git tag or commit. Starting with 0.2, the changelog names the annox release paired with each draft. The heading records the target release. The Git tag (for example, `spec-v0.2` for annox `v0.19.0`) identifies the published snapshot.

The spec and implementation have separate release cycles. We publish a new draft when a set of changes to the rules is ready for implementers. Before 1.0, even decisions scoped to "v1" can change. Version 1.0 will mark a commitment to backward compatibility.

The test vectors were generated with a throwaway reference implementation. They're checked against the worked examples in §3.9 and §4.5, and pass in the Rust reference implementation (`crates/annox-core`).
