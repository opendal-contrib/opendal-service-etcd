#!/usr/bin/env bash
# Licensed to the Apache Software Foundation (ASF) under one
# or more contributor license agreements.  See the NOTICE file
# distributed with this work for additional information
# regarding copyright ownership.  The ASF licenses this file
# to you under the Apache License, Version 2.0 (the
# "License"); you may not use this file except in compliance
# with the License.  You may obtain a copy of the License at
#
#   http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing,
# software distributed under the License is distributed on an
# "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY
# KIND, either express or implied.  See the License for the
# specific language governing permissions and limitations
# under the License.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
cd "${REPO_ROOT}"

fail() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

usage() {
    printf 'usage: %s {standalone|cluster|server-tls|mutual-tls|all}\n' "$0" >&2
    exit 2
}

mode="${1:-}"
case "${mode}" in
    standalone | cluster | server-tls | mutual-tls) ;;
    all)
        for variant in standalone cluster server-tls mutual-tls; do
            bash "${SCRIPT_DIR}/run-tests.sh" "${variant}"
        done
        exit 0
        ;;
    *) usage ;;
esac

for tool in docker openssl python3 cargo; do
    command -v "${tool}" >/dev/null 2>&1 || fail "${tool} is required"
done
docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 is required"

# Ignore any ambient etcd or Compose environment so each mode is self-contained.
unset OPENDAL_ETCD_ENDPOINTS OPENDAL_ETCD_ROOT OPENDAL_ETCD_USERNAME \
    OPENDAL_ETCD_PASSWORD OPENDAL_ETCD_CA_PATH OPENDAL_ETCD_CERT_PATH \
    OPENDAL_ETCD_KEY_PATH OPENDAL_ETCD_MAX_DECODING_MESSAGE_SIZE
unset COMPOSE_FILE COMPOSE_PROJECT_NAME COMPOSE_PROFILES COMPOSE_ENV_FILES

validate_certificates() {
    local ca="${SCRIPT_DIR}/ca.pem"
    local ca_key="${SCRIPT_DIR}/ca-key.pem"
    local server="${SCRIPT_DIR}/server.pem"
    local server_key="${SCRIPT_DIR}/server-key.pem"
    local client="${SCRIPT_DIR}/client.pem"
    local client_key="${SCRIPT_DIR}/client-key.pem"
    local now

    now="$(date +%s)"
    # openssl verify checks the chain and the certificate validity window at now.
    openssl verify -attime "${now}" -CAfile "${ca}" -purpose sslserver \
        "${server}" >/dev/null 2>&1 ||
        fail "server.pem is not a valid server certificate for ca.pem at the current time"
    openssl verify -attime "${now}" -CAfile "${ca}" -purpose sslclient \
        "${client}" >/dev/null 2>&1 ||
        fail "client.pem is not a valid client certificate for ca.pem at the current time"
    for cert in "${ca}" "${server}" "${client}"; do
        openssl x509 -in "${cert}" -noout -checkend 0 >/dev/null 2>&1 ||
            fail "${cert} is expired"
    done
    if ! openssl x509 -in "${server}" -noout -ext subjectAltName 2>/dev/null |
        grep -Eq 'IP Address:127\.0\.0\.1([,[:space:]]|$)'; then
        fail "server.pem SAN does not include 127.0.0.1"
    fi

    check_key_pair() {
        local label="$1" cert="$2" key="$3"
        local cert_pub key_pub
        cert_pub="$(openssl x509 -in "${cert}" -noout -pubkey 2>/dev/null |
            openssl pkey -pubin -outform DER 2>/dev/null |
            sha256sum | awk '{print $1}')"
        key_pub="$(openssl pkey -in "${key}" -pubout -outform DER 2>/dev/null |
            sha256sum | awk '{print $1}')"
        if [[ -z "${cert_pub}" || "${cert_pub}" != "${key_pub}" ]]; then
            fail "${label} certificate and private key do not match"
        fi
    }
    check_key_pair "CA" "${ca}" "${ca_key}"
    check_key_pair "server" "${server}" "${server_key}"
    check_key_pair "client" "${client}" "${client_key}"

    echo "Validated TLS fixture certificates (validity, chain, SAN 127.0.0.1, key pairs)"
}

select_ports() {
    local count="$1"
    python3 - "${count}" <<'PY'
import socket
import sys

count = int(sys.argv[1])
sockets = []
try:
    for _ in range(count):
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.bind(("127.0.0.1", 0))
        sockets.append(sock)
    print(" ".join(str(sock.getsockname()[1]) for sock in sockets))
finally:
    for sock in sockets:
        sock.close()
PY
}

validate_certificates

case "${mode}" in
    standalone)
        read -r -a ports <<<"$(select_ports 2)"
        export ETCD_CLIENT_PORT="${ports[0]}"
        export ETCD_PEER_PORT="${ports[1]}"
        compose_file="${SCRIPT_DIR}/docker-compose-standalone.yml"
        ;;
    cluster)
        read -r -a ports <<<"$(select_ports 6)"
        export ETCD1_CLIENT_PORT="${ports[0]}"
        export ETCD2_CLIENT_PORT="${ports[1]}"
        export ETCD3_CLIENT_PORT="${ports[2]}"
        export ETCD1_PEER_PORT="${ports[3]}"
        export ETCD2_PEER_PORT="${ports[4]}"
        export ETCD3_PEER_PORT="${ports[5]}"
        compose_file="${SCRIPT_DIR}/docker-compose-cluster.yml"
        ;;
    server-tls)
        read -r -a ports <<<"$(select_ports 1)"
        export ETCD_CLIENT_PORT="${ports[0]}"
        compose_file="${SCRIPT_DIR}/docker-compose-standalone-server-tls.yml"
        ;;
    mutual-tls)
        read -r -a ports <<<"$(select_ports 2)"
        export ETCD_CLIENT_PORT="${ports[0]}"
        export ETCD_PEER_PORT="${ports[1]}"
        compose_file="${SCRIPT_DIR}/docker-compose-standalone-tls.yml"
        ;;
esac

project="opendal-etcd-${mode}-$(date +%s)-$$-${RANDOM}"
root_password="opendal"

compose() {
    docker compose --env-file /dev/null -p "${project}" -f "${compose_file}" "$@"
}

cleanup() {
    local status=$?
    trap - EXIT
    set +e
    if [[ -n "${project:-}" && -n "${compose_file:-}" ]]; then
        if ! compose down --volumes --remove-orphans >/dev/null 2>&1; then
            printf 'cleanup: docker compose down failed for project %s\n' "${project}" >&2
            status=1
        fi
        local leftovers
        leftovers="$(docker ps -aq --filter "label=com.docker.compose.project=${project}" 2>/dev/null)"
        if [[ -n "${leftovers}" ]]; then
            printf 'cleanup: containers remain for project %s\n' "${project}" >&2
            status=1
        fi
        leftovers="$(docker network ls -q --filter "label=com.docker.compose.project=${project}" 2>/dev/null)"
        if [[ -n "${leftovers}" ]]; then
            printf 'cleanup: networks remain for project %s\n' "${project}" >&2
            status=1
        fi
        leftovers="$(docker volume ls -q --filter "label=com.docker.compose.project=${project}" 2>/dev/null)"
        if [[ -n "${leftovers}" ]]; then
            printf 'cleanup: volumes remain for project %s\n' "${project}" >&2
            status=1
        fi
    fi
    exit "${status}"
}
trap cleanup EXIT

ctl() {
    local service="$1"
    shift
    compose exec -T "${service}" /usr/local/bin/etcdctl "$@"
}

wait_ready() {
    local attempt
    for attempt in $(seq 1 60); do
        case "${mode}" in
            standalone)
                if ctl etcd --endpoints=http://127.0.0.1:2379 endpoint health >/dev/null 2>&1; then
                    return 0
                fi
                ;;
            cluster)
                if ctl etcd1 --endpoints=http://etcd1:2379,http://etcd2:2379,http://etcd3:2379 \
                    endpoint health >/dev/null 2>&1 &&
                    ctl etcd1 --endpoints=http://127.0.0.1:2379 member list --write-out=json 2>/dev/null |
                    python3 -c 'import json, sys; data = json.load(sys.stdin); sys.exit(0 if len(data.get("members", [])) == 3 else 1)'; then
                    return 0
                fi
                ;;
            server-tls)
                if ctl etcd \
                    --endpoints=https://127.0.0.1:2379 \
                    --cacert=/etc/etcd/certs/ca.pem \
                    endpoint health >/dev/null 2>&1; then
                    return 0
                fi
                ;;
            mutual-tls)
                if ctl etcd \
                    --endpoints=https://127.0.0.1:2379 \
                    --cacert=/etc/etcd/certs/ca.pem \
                    --cert=/etc/etcd/certs/client.pem \
                    --key=/etc/etcd/certs/client-key.pem \
                    endpoint health >/dev/null 2>&1; then
                    return 0
                fi
                ;;
        esac
        sleep 1
    done
    return 1
}

enable_mutual_tls_auth() {
    local tls_flags=(
        --endpoints=https://127.0.0.1:2379
        --cacert=/etc/etcd/certs/ca.pem
        --cert=/etc/etcd/certs/client.pem
        --key=/etc/etcd/certs/client-key.pem
    )
    ctl etcd "${tls_flags[@]}" user add root \
        --new-user-password "${root_password}" >/dev/null
    ctl etcd "${tls_flags[@]}" user grant-role root root >/dev/null
    ctl etcd "${tls_flags[@]}" auth enable >/dev/null

    local attempt authenticated=false
    for attempt in $(seq 1 30); do
        if ctl etcd "${tls_flags[@]}" --user "root:${root_password}" \
            get /__opendal_auth_probe__ >/dev/null 2>&1; then
            authenticated=true
            break
        fi
        sleep 1
    done
    [[ "${authenticated}" == true ]] ||
        fail "authenticated etcd request did not work after enabling auth"
    if ctl etcd "${tls_flags[@]}" get /__opendal_auth_probe__ >/dev/null 2>&1; then
        fail "unauthenticated etcd request succeeded after enabling auth"
    fi
    echo "Enabled etcd authentication and verified unauthenticated access is rejected"
}

echo "Starting etcd fixture mode ${mode} (project ${project})"
compose up -d

if ! wait_ready; then
    printf 'etcd mode %s did not become ready\n' "${mode}" >&2
    compose ps >&2 || true
    compose logs --no-color --tail=100 >&2 || true
    fail "readiness check failed for ${mode}"
fi

if [[ "${mode}" == "mutual-tls" ]]; then
    enable_mutual_tls_auth
fi

export OPENDAL_ETCD_ROOT="/tmp/opendal"
export OPENDAL_ETCD_MAX_DECODING_MESSAGE_SIZE="10485760"

case "${mode}" in
    standalone)
        export OPENDAL_ETCD_ENDPOINTS="http://127.0.0.1:${ETCD_CLIENT_PORT}"
        ;;
    cluster)
        export OPENDAL_ETCD_ENDPOINTS="http://127.0.0.1:${ETCD1_CLIENT_PORT},http://127.0.0.1:${ETCD2_CLIENT_PORT},http://127.0.0.1:${ETCD3_CLIENT_PORT}"
        ;;
    server-tls)
        export OPENDAL_ETCD_ENDPOINTS="https://127.0.0.1:${ETCD_CLIENT_PORT}"
        export OPENDAL_ETCD_CA_PATH="${SCRIPT_DIR}/ca.pem"
        ;;
    mutual-tls)
        export OPENDAL_ETCD_ENDPOINTS="https://127.0.0.1:${ETCD_CLIENT_PORT}"
        export OPENDAL_ETCD_USERNAME="root"
        export OPENDAL_ETCD_PASSWORD="${root_password}"
        export OPENDAL_ETCD_CA_PATH="${SCRIPT_DIR}/ca.pem"
        export OPENDAL_ETCD_CERT_PATH="${SCRIPT_DIR}/client.pem"
        export OPENDAL_ETCD_KEY_PATH="${SCRIPT_DIR}/client-key.pem"
        ;;
esac

cargo test -j 2 --test fixture -- --ignored
echo "etcd fixture mode ${mode} passed"
