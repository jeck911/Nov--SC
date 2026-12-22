# Telemetry schemas

Telemetry schemas are versioned and may change between game patches
without notice. Pin to a schema version and expect breaking changes.

This tooling is intended for viewing your own telemetry data. Collecting
or aggregating other players' data is governed by the Star Citizen
Terms of Service, not by this repository's license.

## Versions

The schema files are in `crates/sc-telemetry-proto/proto/`. The protobuf package name carries the
schema version, for example `sc.game.telemetry.v1`.

Each SDK release matches one game version. `SDK_VERSION.md` names the
game version that this copy of the SDK was taken from. Use the SDK
release that matches the game version you play.

Inside one schema version, a game patch can add fields, deprecate fields
and reserve the numbers of removed fields. A new package version, such
as `v2`, marks a change that breaks existing clients.
