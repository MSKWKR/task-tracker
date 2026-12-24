#!/bin/sh
# Restore a backup made by backup.sh, run by the Compose `restore` service.
#
#   restore.sh latest          the newest backup
#   restore.sh <file name>     a particular one
#
# The backup is loaded into a new database first and swapped in only if that
# worked. The current database is renamed, never dropped, so a mistaken
# restore can be undone. Everyone has to log in again afterwards.
set -eu

dir=/backups
db="${PGDATABASE:?}"
: "${PGHOST:?}" "${PGUSER:?}" "${PGPASSWORD:?}"

case "${1:-}" in
  '') echo "usage: restore.sh latest|<file name>; available:" >&2; ls -1 "$dir" >&2; exit 2 ;;
  latest) file="$(find "$dir" -maxdepth 1 -name '*.dump' | sort | tail -n 1)" ;;
  *) file="$dir/${1##*/}" ;;
esac
if [ -z "$file" ] || [ ! -f "$file" ]; then
  echo "restore: no such backup" >&2
  exit 1
fi

admin() { psql -X -v ON_ERROR_STOP=1 -At "$@"; }

busy="$(admin -d postgres -v db="$db" <<'SQL'
SELECT count(*) FROM pg_stat_activity WHERE datname = :'db';
SQL
)"
if [ "$busy" != 0 ]; then
  echo "restore: $busy connection(s) still open; stop the app and backup services first" >&2
  exit 1
fi

stamp="$(date -u +%Y%m%d%H%M%S)"
fresh="${db}_restore_$stamp"
previous="${db}_before_$stamp"

# The roles must exist before the dump can hand its tables to them.
db-init.sh

createdb --template=template0 "$fresh"
if ! pg_restore --exit-on-error --single-transaction --dbname="$fresh" "$file"; then
  dropdb "$fresh"
  echo "restore: failed; the current database was not touched" >&2
  exit 1
fi
echo "restore: ${file##*/} holds $(admin -d "$fresh" -c 'SELECT count(*) FROM tasks') task(s)"

admin -d postgres --single-transaction -v db="$db" -v fresh="$fresh" -v previous="$previous" <<'SQL'
ALTER DATABASE :"db" RENAME TO :"previous";
ALTER DATABASE :"fresh" RENAME TO :"db";
SQL
db-init.sh

echo "restore: done. The previous data is kept as database $previous."
echo "restore: once you are sure, remove it with:"
echo "  docker compose exec db dropdb -U $PGUSER $previous"
