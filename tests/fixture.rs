// Licensed to the Apache Software Foundation (ASF) under one
// or more contributor license agreements.  See the NOTICE file
// distributed with this work for additional information
// regarding copyright ownership.  The ASF licenses this file
// to you under the Apache License, Version 2.0 (the
// "License"); you may not use this file except in compliance
// with the License.  You may obtain a copy of the License at
//
//   http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing,
// software distributed under the License is distributed on an
// "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY
// KIND, either express or implied.  See the License for the
// specific language governing permissions and limitations
// under the License.

use std::collections::HashMap;
use std::env;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use opendal_core::{Configurator, Entry, EntryMode, ErrorKind, Operator};
use opendal_service_etcd::{Etcd, EtcdConfig};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn env_config() -> HashMap<String, String> {
    env::vars()
        .filter_map(|(key, value)| {
            let key = key.strip_prefix("OPENDAL_ETCD_")?;
            (value != "__OPENDAL_TEST_UNSET__" && !value.is_empty())
                .then(|| (key.to_ascii_lowercase(), value))
        })
        .collect()
}

fn unique_prefix(label: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be after the Unix epoch")
        .as_nanos();
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!(
        "opendal-fixture-{label}-{}-{nanos}-{sequence}/",
        std::process::id()
    )
}

async fn cleanup(op: &Operator, paths: &[String]) -> opendal_core::Result<()> {
    let mut first_error = None;
    for path in paths {
        if let Err(err) = op.delete(path).await {
            eprintln!("Failed to delete {path}: {err}");
            if first_error.is_none() {
                first_error = Some(err);
            }
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

#[test]
fn config_maps_all_eight_environment_keys() {
    let values = [
        ("endpoints", "https://127.0.0.1:2379"),
        ("username", "root"),
        ("password", "fixture-password"),
        ("root", "/tmp/opendal/"),
        ("ca_path", "ca.pem"),
        ("cert_path", "client.pem"),
        ("key_path", "client-key.pem"),
        ("max_decoding_message_size", "10485760"),
    ];
    let config = EtcdConfig::from_iter(
        values
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.to_string())),
    )
    .unwrap();

    assert_eq!(config.endpoints.as_deref(), Some("https://127.0.0.1:2379"));
    assert_eq!(config.username.as_deref(), Some("root"));
    assert_eq!(config.password.as_deref(), Some("fixture-password"));
    assert_eq!(config.root.as_deref(), Some("/tmp/opendal/"));
    assert_eq!(config.ca_path.as_deref(), Some("ca.pem"));
    assert_eq!(config.cert_path.as_deref(), Some("client.pem"));
    assert_eq!(config.key_path.as_deref(), Some("client-key.pem"));
    assert_eq!(config.max_decoding_message_size, Some(10_485_760));
}

#[derive(Debug)]
struct RoundTrip {
    stat_len: u64,
    read: Vec<u8>,
    range: Vec<u8>,
    is_dir: bool,
    entries: Vec<(String, EntryMode)>,
    large_stat_len: u64,
    large_matches: bool,
    trust_error: Option<ErrorKind>,
    no_client_error: Option<ErrorKind>,
    no_auth_kind: Option<ErrorKind>,
    wrong_auth_kind: Option<ErrorKind>,
}

#[tokio::test]
#[ignore = "requires the local etcd fixture"]
async fn real_service_round_trip() {
    let config = env_config();
    assert!(
        config.contains_key("endpoints"),
        "missing OPENDAL_ETCD_ENDPOINTS"
    );
    assert!(config.contains_key("root"), "missing OPENDAL_ETCD_ROOT");
    assert_eq!(
        config.get("max_decoding_message_size").map(String::as_str),
        Some("10485760"),
        "the fixture must configure OPENDAL_ETCD_MAX_DECODING_MESSAGE_SIZE"
    );

    let tls = config
        .get("endpoints")
        .is_some_and(|endpoints| endpoints.starts_with("https://"));
    let mutual_tls = config.contains_key("cert_path");
    if tls {
        assert!(
            config.contains_key("ca_path"),
            "HTTPS fixtures must configure OPENDAL_ETCD_CA_PATH"
        );
    }
    if mutual_tls {
        for key in [
            "endpoints",
            "root",
            "username",
            "password",
            "ca_path",
            "cert_path",
            "key_path",
            "max_decoding_message_size",
        ] {
            assert!(
                config.contains_key(key),
                "missing OPENDAL_ETCD_{key} for the mutual TLS fixture"
            );
        }
    } else {
        assert!(!config.contains_key("cert_path"));
        assert!(!config.contains_key("key_path"));
        assert!(!config.contains_key("username"));
        assert!(!config.contains_key("password"));
    }

    let raw_root = config.get("root").expect("root checked above");
    let mut expected_root = if raw_root.starts_with('/') {
        raw_root.clone()
    } else {
        format!("/{raw_root}")
    };
    if !expected_root.ends_with('/') {
        expected_root.push('/');
    }

    let op = Operator::from_iter::<Etcd>(config.clone()).unwrap();
    assert_eq!(op.info().root(), expected_root);

    let prefix = unique_prefix("roundtrip");
    let empty_dir = format!("{prefix}empty/");
    let nested_file = format!("{prefix}implicit/file.txt");
    let large_file = format!("{prefix}large.bin");
    let data = b"fixture-data";
    let large_data = vec![0x5a; 5 * 1024 * 1024];
    let paths = vec![nested_file.clone(), empty_dir.clone(), large_file.clone()];

    let outcome = async {
        op.create_dir(&empty_dir).await?;
        op.write(&nested_file, data.as_slice()).await?;
        let stat = op.stat(&nested_file).await?;
        let read = op.read(&nested_file).await?.to_vec();
        let range = op.read_with(&nested_file).range(2..9).await?.to_vec();
        let dir_stat = op.stat(&empty_dir).await?;

        op.write(&large_file, large_data.clone()).await?;
        let large_stat = op.stat(&large_file).await?;
        let large_read = op.read(&large_file).await?.to_vec();
        let large_matches = large_read == large_data;

        let mut entries = op.list_with(&prefix).recursive(true).await?;
        entries.sort_unstable_by(|left, right| left.path().cmp(right.path()));
        let entries = entries
            .into_iter()
            .map(|entry| (entry.path().to_string(), entry.metadata().mode()))
            .collect::<Vec<_>>();

        let mut trust_error = None;
        if tls {
            // Remove only the trust anchor so the remaining TLS and auth settings
            // would succeed if server certificate verification were not enforced.
            let mut untrusted = config.clone();
            untrusted.remove("ca_path");
            let untrusted_op = Operator::from_iter::<Etcd>(untrusted).unwrap();
            trust_error = untrusted_op
                .read(&nested_file)
                .await
                .err()
                .map(|err| err.kind());
        }

        let mut no_client_error = None;
        let mut no_auth_kind = None;
        let mut wrong_auth_kind = None;
        if mutual_tls {
            // Keep the trusted CA and valid credentials while dropping only the
            // client identity, so an auth or trust failure cannot pass this check.
            let mut no_client = config.clone();
            no_client.remove("cert_path");
            no_client.remove("key_path");
            let no_client_op = Operator::from_iter::<Etcd>(no_client).unwrap();
            no_client_error = no_client_op
                .read(&nested_file)
                .await
                .err()
                .map(|err| err.kind());

            let mut no_auth = config.clone();
            no_auth.remove("username");
            no_auth.remove("password");
            let no_auth_op = Operator::from_iter::<Etcd>(no_auth).unwrap();
            no_auth_kind = no_auth_op
                .read(&nested_file)
                .await
                .err()
                .map(|err| err.kind());

            let mut wrong_auth = config.clone();
            wrong_auth.insert("password".to_string(), "wrong-fixture-password".to_string());
            let wrong_auth_op = Operator::from_iter::<Etcd>(wrong_auth).unwrap();
            wrong_auth_kind = wrong_auth_op
                .read(&nested_file)
                .await
                .err()
                .map(|err| err.kind());
        }

        Ok::<_, opendal_core::Error>(RoundTrip {
            stat_len: stat.content_length(),
            read,
            range,
            is_dir: dir_stat.is_dir(),
            entries,
            large_stat_len: large_stat.content_length(),
            large_matches,
            trust_error,
            no_client_error,
            no_auth_kind,
            wrong_auth_kind,
        })
    }
    .await;

    // Cleanup must not depend on the assertions or listing under test.
    let cleanup_result = cleanup(&op, &paths).await;
    let outcome = outcome.unwrap();
    cleanup_result.unwrap();

    for path in &paths {
        assert_eq!(
            op.stat(path).await.unwrap_err().kind(),
            ErrorKind::NotFound,
            "{path} should be removed"
        );
    }

    assert_eq!(outcome.stat_len, data.len() as u64);
    assert_eq!(outcome.read, data);
    assert_eq!(outcome.range, data[2..9]);
    assert!(outcome.is_dir);
    for expected in [&empty_dir, &nested_file, &large_file] {
        assert!(
            outcome.entries.iter().any(|(path, _)| path == expected),
            "recursive listing is missing {expected}: {:?}",
            outcome.entries
        );
    }
    assert_eq!(
        outcome
            .entries
            .iter()
            .find(|(path, _)| path == &empty_dir)
            .map(|(_, mode)| *mode),
        Some(EntryMode::DIR)
    );
    assert_eq!(outcome.large_stat_len, large_data.len() as u64);
    assert!(
        outcome.large_matches,
        "large value did not match after decoding with max_decoding_message_size"
    );

    if tls {
        assert!(
            outcome.trust_error.is_some(),
            "HTTPS endpoint accepted a client without the trusted CA"
        );
        assert_ne!(
            outcome.trust_error,
            Some(ErrorKind::PermissionDenied),
            "missing CA must fail server trust, not etcd authentication"
        );
        assert_ne!(
            outcome.trust_error,
            Some(ErrorKind::NotFound),
            "missing CA must fail before reaching the object lookup"
        );
    }
    if mutual_tls {
        assert!(
            outcome.no_client_error.is_some(),
            "mutual TLS endpoint accepted a client without a certificate and key"
        );
        assert_ne!(
            outcome.no_client_error,
            Some(ErrorKind::PermissionDenied),
            "missing client identity must fail TLS, not etcd authentication"
        );
        assert_ne!(
            outcome.no_client_error,
            Some(ErrorKind::NotFound),
            "missing client identity must fail before reaching the object lookup"
        );
        assert_eq!(
            outcome.no_auth_kind,
            Some(ErrorKind::PermissionDenied),
            "unauthenticated access must be rejected after enabling etcd auth"
        );
        assert_eq!(
            outcome.wrong_auth_kind,
            Some(ErrorKind::PermissionDenied),
            "invalid credentials must be rejected"
        );
    }
}

#[tokio::test]
#[ignore = "requires the local etcd fixture"]
async fn native_recursive_list_without_simulation() {
    let config = env_config();
    assert!(
        config.contains_key("endpoints"),
        "missing OPENDAL_ETCD_ENDPOINTS"
    );
    let op = Operator::from_iter::<Etcd>(config).unwrap();
    let native = Operator::from_parts(op.base_context().clone(), op.base_service().clone());
    let prefix = unique_prefix("native");
    let empty_dir = format!("{prefix}empty/");
    let nested_file = format!("{prefix}implicit/file.txt");
    let paths = vec![nested_file.clone(), empty_dir.clone()];

    let outcome = async {
        op.create_dir(&empty_dir).await?;
        op.write(&nested_file, "data").await?;
        let mut entries = native.list_with(&prefix).recursive(true).await?;
        entries.sort_unstable_by(|left, right| left.path().cmp(right.path()));
        Ok::<_, opendal_core::Error>(entries)
    }
    .await;

    let cleanup_result = cleanup(&op, &paths).await;
    let entries = outcome.unwrap();
    cleanup_result.unwrap();

    assert_eq!(
        entries.iter().map(Entry::path).collect::<Vec<_>>(),
        [empty_dir.as_str(), nested_file.as_str()]
    );
    assert_eq!(entries[0].metadata().mode(), EntryMode::DIR);
    assert!(native.info().capability().list_with_recursive());
}
