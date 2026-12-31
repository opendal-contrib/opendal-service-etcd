# etcd test fixture

This directory contains the self-contained real etcd test fixture. It requires
only this checkout, Docker with Docker Compose v2, OpenSSL, Python 3, and the
Rust toolchain used by the repository (including `protoc`). No Apache OpenDAL
checkout, external service, or secret is needed.

## Modes

| Mode | Compose file | Server configuration |
| --- | --- | --- |
| `standalone` | `docker-compose-standalone.yml` | Single member, plain HTTP |
| `cluster` | `docker-compose-cluster.yml` | Three members with a local quorum |
| `server-tls` | `docker-compose-standalone-server-tls.yml` | HTTPS server authenticated by `ca.pem` |
| `mutual-tls` | `docker-compose-standalone-tls.yml` | HTTPS with client certificates and etcd auth enabled |

All Compose ports are bound to `127.0.0.1` and can be overridden through the
`ETCD*_PORT` environment variables. The test runner allocates free loopback
ports and uses a unique Compose project name for every invocation so runs do not
collide with other services on the host.

## Running locally

Run all four modes from the repository root:

```shell
./.github/services/etcd/run-tests.sh all
```

Or run one mode:

```shell
./.github/services/etcd/run-tests.sh standalone
./.github/services/etcd/run-tests.sh cluster
./.github/services/etcd/run-tests.sh server-tls
./.github/services/etcd/run-tests.sh mutual-tls
```

For each mode the runner:

1. Validates the test-only certificate validity window, chain, server SAN
   (`127.0.0.1`), and matching certificate/key pairs with OpenSSL. It never
   prints key material.
2. Validates the Compose usage, starts the mode, and waits until every endpoint
   is ready (including all three cluster members).
3. For `mutual-tls`, creates the test-only `root` user with the credential
   `opendal`, enables etcd auth, and verifies that unauthenticated requests are
   rejected.
4. Exports the applicable `OPENDAL_ETCD_*` variables and runs
   `cargo test --test fixture -- --ignored`, which exercises real reads,
   writes, stats, directory markers, recursive listing, cleanup, large values
   decoded with `OPENDAL_ETCD_MAX_DECODING_MESSAGE_SIZE`, TLS trust rejection,
   and mutual TLS authentication.
5. Tears down only its own Compose project with `down --volumes --remove-orphans`
   and verifies that no containers, networks, or volumes from that project
   remain.

The runner does not read `.env` files and clears ambient `OPENDAL_ETCD_*`
variables before setting the selected mode's configuration.

## Environment keys

All eight `EtcdConfig` keys are covered across the four modes:

| Variable | Modes | Local fixture value |
| --- | --- | --- |
| `OPENDAL_ETCD_ENDPOINTS` | All | `http://127.0.0.1:<port>`; comma-separated for `cluster`; `https://127.0.0.1:<port>` for TLS |
| `OPENDAL_ETCD_ROOT` | All | `/tmp/opendal` |
| `OPENDAL_ETCD_USERNAME` | `mutual-tls` | `root` |
| `OPENDAL_ETCD_PASSWORD` | `mutual-tls` | `opendal` (public test-only credential) |
| `OPENDAL_ETCD_CA_PATH` | `server-tls`, `mutual-tls` | `ca.pem` in this directory |
| `OPENDAL_ETCD_CERT_PATH` | `mutual-tls` | `client.pem` in this directory |
| `OPENDAL_ETCD_KEY_PATH` | `mutual-tls` | `client-key.pem` in this directory |
| `OPENDAL_ETCD_MAX_DECODING_MESSAGE_SIZE` | All | `10485760` |

The root `.env.example` contains the corresponding sample configuration for
users. Tests create unique disposable prefixes under the configured root and
delete only the paths they created.

To run the tests manually against an already configured etcd instance, set the
applicable variables and run:

```shell
cargo test --test fixture -- --ignored
```

## Test-only certificates

The Compose files and public test-only certificates in this directory are
restored from the Apache OpenDAL etcd fixture under the Apache License 2.0.
They are intentionally public and valid only for local loopback tests; never
use them for a real service. The server certificate expires on 2028-07-24 UTC,
and the runner checks validity and SANs before starting a mode.

The `mutual-tls` mode enables etcd authentication at runtime after readiness.
The fixture uses the public test-only credential `root` / `opendal`; it is not
a secret and must not be reused outside this fixture.
