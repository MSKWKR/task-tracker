#!/bin/sh
# Logical backups of the task database, run by the Compose `backup` service.
#
#   backup.sh loop     back up whenever the newest backup is a day old
#   backup.sh once     back up now (do this before every upgrade)
#   backup.sh healthy  exit 0 while the newest backup is recent enough
#
# Connects as the read-only backup role. Sessions and cache are left out: they
# are worthless in a restore, and a copied session table is a liability.
# These files sit on the same disk as the database. Copy them to another
# machine as well, or a dead disk takes both (knowledge/deployment.md).
set -eu
umask 077

dir=/backups
keep="${BACKUP_KEEP:-30}"
: "${PGHOST:?}" "${PGDATABASE:?}" "${PGUSER:?}" "${PGPASSWORD:?}"

case "$keep" in
  '' | *[!0-9]* | 0) echo "backup: BACKUP_KEEP must be a positive number" >&2; exit 2 ;;
esac

newer_than_minutes() {
  [ -n "$(find "$dir" -maxdepth 1 -name "$PGDATABASE-*.dump" -mmin "-$1")" ]
}

once() {
  stamp="$(date -u +%Y%m%dT%H%M%SZ)"
  partial="$dir/.partial-$stamp"
  trap 'rm -f "$partial"' EXIT
  pg_dump --format=custom --no-password --file="$partial" \
    --exclude-table-data=public.sessions \
    --exclude-table-data=public.cache \
    --exclude-table-data=public.cache_locks
  # A file counts as a backup only once it reads back and holds the tasks.
  pg_restore --list "$partial" > /tmp/contents
  grep -q 'TABLE DATA public tasks ' /tmp/contents
  mv "$partial" "$dir/$PGDATABASE-$stamp.dump"
  echo "backup: wrote $PGDATABASE-$stamp.dump"
  # Keep the newest files by count, so an outage never expires old backups.
  find "$dir" -maxdepth 1 -name "$PGDATABASE-*.dump" | sort | head -n "-$keep" |
    while IFS= read -r old; do
      rm -f "$old"
      echo "backup: removed ${old##*/}"
    done
}

case "${1:-loop}" in
  once) once ;;
  healthy) newer_than_minutes 1560 ;;
  loop)
    while :; do
      if ! newer_than_minutes 1440; then
        "$0" once || echo "backup: FAILED, trying again in 10 minutes" >&2
      fi
      sleep 600
    done
    ;;
  *) echo "usage: backup.sh loop|once|healthy" >&2; exit 2 ;;
esac
