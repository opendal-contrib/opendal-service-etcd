# Changelog

## [Unreleased]

### Added

- Self-contained real etcd test fixture covering standalone, cluster, server TLS, and mutual TLS modes, plus `.env.example` documenting all `OPENDAL_ETCD_*` configuration keys.

### Changed

- Packaged as an independently maintained community crate built against the published `opendal-core` 0.60.0 crate, with standalone Apache-2.0 licensing and support documentation, a compatibility table, and an `Operator::from_uri` registration example.
- Removed the fixed 10-second connection pool acquisition timeout and the direct `tokio` dependency.
