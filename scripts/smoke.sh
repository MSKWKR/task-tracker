#!/usr/bin/env bash
# Start the whole Compose stack from scratch and use it the way an operator
# would: log in, save a task, back up, lose data, restore.
#
#   bash scripts/smoke.sh            # builds the images first
#   APP_IMAGE=… DB_IMAGE=… bash scripts/smoke.sh   # tests existing images
#
# Runs as its own Compose project with its own port, network and volumes, and
# removes them again. It never touches a real deployment or its .env.
set -euo pipefail
cd "$(dirname "$0")/.."

port="${SMOKE_PORT:-18080}"
subnet="${SMOKE_SUBNET:-10.213.48}"
base="http://localhost:$port"
work="$(mktemp -d)"

sh scripts/init-env.sh "$work/env" >/dev/null
sed -i \
  -e "s|^APP_URL=.*|APP_URL=$base|" \
  -e "s|^APP_PORT=.*|APP_PORT=$port|" \
  -e "s|^FRONTEND_SUBNET=.*|FRONTEND_SUBNET=$subnet.0/24|" \
  -e "s|^TRUSTED_PROXIES=.*|TRUSTED_PROXIES=$subnet.1|" \
  "$work/env"
password="$(sed -n 's/^ADMIN_PASSWORD=//p' "$work/env")"

dc() { docker compose -p task-tracker-smoke --env-file "$work/env" "$@"; }
cleanup() {
  status=$?
  if [ "$status" != 0 ]; then dc ps -a || true; dc logs --tail 40 || true; fi
  dc --profile seed --profile restore down --volumes --timeout 3 >/dev/null 2>&1 || true
  rm -rf "$work"
  exit "$status"
}
trap cleanup EXIT

step() { printf '\n== %s\n' "$*"; }
fail() { echo "SMOKE FAILED: $*" >&2; exit 1; }
wait_healthy() {
  for _ in $(seq 60); do
    [ "$(docker inspect -f '{{.State.Health.Status}}' "$(dc ps -q "$1")" 2>/dev/null)" = healthy ] && return
    sleep 1
  done
  fail "$1 did not become healthy"
}
# Requests carry the headers a browser sends from the app's own pages.
jar="$work/jar"
request() { curl -sS -b "$jar" -c "$jar" -H 'Sec-Fetch-Site: same-origin' "$@"; }
code() { request -o /dev/null -w '%{http_code}' "$@"; }
# Prints the status and where it leads: the board, or back to the login page.
login() { request -o /dev/null -w '%{http_code} %{redirect_url}' -H "Referer: $base/login" -X POST "$base/login" --data-urlencode "email=admin@example.com" --data-urlencode "password=$1" "${@:2}"; }
sql() { dc exec -T db psql -U task_tracker_admin -d task_tracker -Atc "$1"; }
expect() { [ "$2" = "$3" ] || fail "$1: expected $3, got $2"; echo "ok: $1"; }

if [ -z "${APP_IMAGE:-}" ]; then step "Build"; dc build --quiet app db; fi

step "Start"
dc up -d --no-build --quiet-pull
wait_healthy app
dc run --rm seed
dc run --rm seed
expect "seeding twice leaves one user" "$(sql 'select count(*) from users')" 1

step "Containers"
expect "app runs unprivileged" "$(dc exec -T app id -u)" 10001
expect "db runs unprivileged" "$(dc exec -T db id -u)" 70
expect "app has no admin or superuser secret" \
  "$(dc exec -T app env | grep -cE '^(ADMIN|POSTGRES|MIGRATOR|BACKUP)_' || true)" 0
app_role() { dc exec -T db psql -U task_tracker_admin -d task_tracker -v ON_ERROR_STOP=1 -c "SET ROLE $1" -c "$2" >/dev/null 2>&1; }
app_role task_tracker_app "SELECT 1 FROM tasks" || fail "app role cannot read"
app_role task_tracker_app "CREATE TABLE nope (id int)" && fail "app role can create tables"
app_role task_tracker_app "DROP TABLE tasks" && fail "app role can drop tables"
app_role task_tracker_backup "DELETE FROM tasks" && fail "backup role can write"
echo "ok: database roles are limited"

step "Use"
expect "guest is sent to login" "$(code "$base/")" 302
expect "login" "$(login "$password")" "302 $base/"
expect "board" "$(code "$base/")" 200
expect "task without notes is saved" \
  "$(code -X POST "$base/tasks" -d title=survivor -d deadline=2030-01-31 -d notes=)" 302
expect "stored" "$(sql "select title || '|' || deadline || '|' || notes from tasks")" "survivor|2030-01-31|"
expect "cross-site post is refused" \
  "$(curl -sS -b "$jar" -o /dev/null -w '%{http_code}' -H 'Sec-Fetch-Site: cross-site' -X POST "$base/tasks" -d title=evil -d deadline=2030-01-31)" 403
asset="$(request "$base/" | grep -o '/build/assets/app-[^"]*\.js' | head -1)"
expect "assets are served" "$(code "$base$asset")" 200

step "Login limit behind a proxy at $subnet.1"
rm -f "$jar"
for _ in 1 2 3 4 5; do login wrong-password -H 'X-Forwarded-For: 203.0.113.7' >/dev/null; done
expect "that client is limited" "$(login wrong-password -H 'X-Forwarded-For: 203.0.113.7')" "429 "
expect "the owner elsewhere is not" "$(login "$password" -H 'X-Forwarded-For: 198.51.100.9')" "302 $base/"

step "Backup and restore"
wait_healthy backup
dc exec -T backup backup.sh once
sql "delete from tasks" >/dev/null
if dc run --rm restore latest 2>/dev/null; then fail "restore ran while the app was connected"; fi
dc stop app backup
dc run --rm restore latest
dc up -d --no-build
wait_healthy app
expect "the task is back" "$(sql 'select title from tasks')" survivor
expect "old sessions are gone" "$(code "$base/")" 302
expect "login after restore" "$(login "$password")" "302 $base/"
expect "a new task can be saved" \
  "$(code -X POST "$base/tasks" -d title=after -d deadline=2030-01-31)" 302
app_role task_tracker_app "DROP TABLE tasks" && fail "app role gained rights in the restore"

printf '\nSMOKE PASSED\n'
