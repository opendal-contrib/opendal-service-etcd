# opendal-service-etcd

[![CI](https://github.com/opendal-contrib/opendal-service-etcd/actions/workflows/ci.yml/badge.svg)](https://github.com/opendal-contrib/opendal-service-etcd/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/opendal-service-etcd.svg)](https://crates.io/crates/opendal-service-etcd)
[![docs.rs](https://docs.rs/opendal-service-etcd/badge.svg)](https://docs.rs/opendal-service-etcd)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/LICENSE)

`opendal-service-etcd` is independently developed and released and
community-maintained outside the Apache Software Foundation (ASF). It is
derived from the etcd service implementation originally developed in Apache
OpenDAL. The Apache OpenDAL PMC does not maintain, audit, endorse, provide user support, or handle security/CVE reports for this project.
Apache OpenDAL, OpenDAL, and Apache are trademarks of the Apache Software Foundation.

`opendal-service-etcd` provides a key-value storage backend backed by etcd for
applications built with [`opendal-core`](https://crates.io/crates/opendal-core).

## Compatibility

| `opendal-service-etcd` | `opendal-core` | Minimum Rust |
| --- | --- | --- |
| 0.60.0 | 0.60.0 | 1.95 |

## Use with `opendal-core`

Add the split crates directly:

```shell
cargo add opendal-core opendal-service-etcd
```

Pass a configured service builder to `Operator::new`:

```rust
use opendal_core::{Operator, OperatorRegistry, Result};
use opendal_service_etcd::{register_etcd_service, Etcd};

fn build_operator(builder: Etcd) -> Result<Operator> {
    Operator::new(builder)
}

fn register_for_uri() {
    register_etcd_service(OperatorRegistry::get());
}

fn build_from_uri() -> Result<Operator> {
    register_etcd_service(OperatorRegistry::get());
    Operator::from_uri("etcd://127.0.0.1:2379/app")
}
```

`register_etcd_service` registers the `etcd` scheme with the process-wide
`OperatorRegistry` for `Operator::from_uri` and `Operator::via_iter`. Direct
construction with `Operator::new` does not require registration.

## Documentation

- [Rust API documentation](https://docs.rs/opendal-service-etcd)
- [opendal-service-etcd on crates.io](https://crates.io/crates/opendal-service-etcd)
- [`opendal-core` documentation](https://docs.rs/opendal-core)

## Testing

Run unit and doc tests:

```shell
cargo test
```

Run the real etcd behavior tests for all four fixture modes (requires Docker
Compose v2, OpenSSL, Python 3, and `protoc`):

```shell
./.github/services/etcd/run-tests.sh all
```

The script allocates isolated loopback ports, validates the public test-only
TLS certificates, waits for etcd readiness, enables authentication for mutual
TLS, and removes only its own Compose project afterward. Run a single mode with
`standalone`, `cluster`, `server-tls`, or `mutual-tls`. See
[`.github/services/etcd/README.md`](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/.github/services/etcd/README.md)
and [`.env.example`](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/.env.example)
for the fixture configuration and all eight `OPENDAL_ETCD_*` environment keys.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/LICENSE) and [NOTICE](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/NOTICE).
