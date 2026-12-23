#!/usr/bin/env bash
# Runs tests/postgres.rs against one disposable PostgreSQL container without a
# network. Build first: cargo +1.99.1 test --locked --features postgres --no-run
# Follows adapters/postgres/test.sh of Open Sync, whose schema it uses.
set -euo pipefail
cd "$(dirname "$0")"
image='postgres@sha256:f2f98726820d0342055351c6e9d36e705f5bfffb3dd53ff556325114b08afb6d'
schema=$(cargo +1.99.1 metadata --locked --offline --format-version 1 --features postgres | python3 -Ic '
import json, pathlib, sys
packages = json.load(sys.stdin)["packages"]
core, = (p for p in packages if p["name"] == "open-sync-core")
print(pathlib.Path(core["manifest_path"]).parent / "storage/postgres/schema.sql")')
program=${VAULT_EXCHANGE_TEST:-$(cargo +1.99.1 test --locked --offline --features postgres --test postgres \
    --no-run --message-format=json 2>/dev/null | python3 -Ic '
import json, sys
found = [m for m in map(json.loads, sys.stdin) if m.get("executable") and m["target"]["name"] == "postgres"]
print(found[-1]["executable"])')}
test -f "$schema" -a -x "$program" -a "$(id -u)" -ne 0
docker image inspect "$image" >/dev/null
root=$(mktemp -d "${TMPDIR:-/tmp}/vault-exchange.XXXXXX")
mkdir -m 700 "$root/run"
cid=
cleanup() {
    if [[ -n "$cid" ]]; then docker rm -f -v "$cid" >/dev/null; fi
    rm -rf -- "$root"
}
trap cleanup EXIT
# No network and no published port. The private socket folder is the only way in.
cid=$(docker run -d --pull never --name "vault-exchange-$(basename "$root" | tr -cd 'A-Za-z0-9')" \
    --network none --memory 512m --cpus 1 --pids-limit 128 --cap-drop ALL \
    --security-opt no-new-privileges --user "$(id -u):$(id -g)" \
    -v "$root/run:/var/run/postgresql" --env POSTGRES_HOST_AUTH_METHOD=trust \
    --env POSTGRES_DB=opensync_fixture --env PGDATA=/var/lib/postgresql/data/fixture \
    "$image" -c listen_addresses='')
ready=
for _ in {1..60}; do
    # The first process becomes postgres only after the initial setup is over.
    if [[ "$(docker exec "$cid" cat /proc/1/comm 2>/dev/null)" == postgres ]] &&
        docker exec "$cid" pg_isready -q -U postgres; then
        ready=1
        break
    fi
    sleep 1
done
[[ -n "$ready" ]] || { echo 'the disposable database did not start' >&2; exit 1; }
sql() { docker exec -i "$cid" psql -X -q -v ON_ERROR_STOP=1 -U postgres -d opensync_fixture; }
sql < "$schema"
sql <<<'CREATE ROLE open_sync_native LOGIN NOINHERIT; GRANT open_sync_gateway TO open_sync_native;'
VAULT_EXCHANGE_CID="$cid" VAULT_EXCHANGE_SOCKET="$root/run" "$program" --ignored --nocapture
echo 'exchange over a disposable PostgreSQL passed'
