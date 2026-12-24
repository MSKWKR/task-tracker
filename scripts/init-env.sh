#!/bin/sh
# Write .env from .env.example with a fresh random value for every secret.
# Refuses to touch an existing .env, because its database passwords belong to
# the data that is already there.
#
#   sh scripts/init-env.sh [output file]
set -eu
umask 077
root="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:-$root/.env}"

if [ -e "$out" ]; then
  echo "$out already exists; not changing it" >&2
  exit 1
fi

hex() { od -An -N "$1" -tx1 /dev/urandom | tr -d ' \n'; }

app_db_password="$(hex 24)"
while IFS= read -r line; do
  case "$line" in
    APP_KEY=CHANGE_ME) line="APP_KEY=base64:$(head -c 32 /dev/urandom | base64)" ;;
    DATABASE_URL=*CHANGE_ME*) line="${line%%CHANGE_ME*}$app_db_password${line#*CHANGE_ME}" ;;
    APP_DB_PASSWORD=CHANGE_ME) line="APP_DB_PASSWORD=$app_db_password" ;;
    ADMIN_PASSWORD=CHANGE_ME) line="ADMIN_PASSWORD=$(hex 12)" ;;
    *=CHANGE_ME) line="${line%CHANGE_ME}$(hex 24)" ;;
  esac
  printf '%s\n' "$line"
done < "$root/.env.example" > "$out"

echo "Wrote $out. Now set APP_URL, APP_TIMEZONE and ADMIN_EMAIL in it."
echo "The first login password is ADMIN_PASSWORD in that file."
