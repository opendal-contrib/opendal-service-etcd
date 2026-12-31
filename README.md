# Apache OpenDAL™ etcd Service

[![CI](https://github.com/opendal-contrib/opendal-service-etcd/actions/workflows/ci.yml/badge.svg)](https://github.com/opendal-contrib/opendal-service-etcd/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/LICENSE)

> **Note:** This project is maintained by the Apache OpenDAL™ PMC as a community-supported out-of-tree component under `opendal-contrib`. It is developed and released independently outside the Apache Software Foundation (ASF) release process. Apache OpenDAL, OpenDAL, and Apache are trademarks of the Apache Software Foundation.

`opendal-service-etcd` provides a key-value storage backend backed by etcd for
applications built with Apache OpenDAL™.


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
```

`register_for_uri` is only needed for scheme-driven construction through
`Operator::from_uri` or `Operator::via_iter`.

Services that send HTTP requests also require an HTTP transport in
`OperationContext`. See the
[`opendal-core` composition example](https://crates.io/crates/opendal-core).

## Documentation

- [Service configuration and examples](https://opendal.apache.org/services/etcd)
- [Rust API documentation](https://docs.rs/opendal-service-etcd)
- [Apache OpenDAL documentation](https://opendal.apache.org/docs/)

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
[`.github/services/etcd/README.md`](.github/services/etcd/README.md) and
[`.env.example`](.env.example) for the fixture configuration and all eight
`OPENDAL_ETCD_*` environment keys.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/LICENSE) and [NOTICE](https://github.com/opendal-contrib/opendal-service-etcd/blob/main/NOTICE).
