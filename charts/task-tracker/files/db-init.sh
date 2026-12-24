#!/bin/sh
# Idempotent least-privilege role setup, run as the PostgreSQL bootstrap
# superuser by a one-off init job (Compose `db-init` service / Helm hook
# Job / postgres entrypoint initdb on a fresh volume). The application
# itself NEVER connects as the bootstrap user:
#
#   task_tracker_migrator  DDL only via migrations; owns the app tables.
#   task_tracker_app       DML only (SELECT/INSERT/UPDATE/DELETE +
#                          sequence usage). No DDL, no superuser,
#                          no CREATEDB/CREATEROLE/REPLICATION/BYPASSRLS.
#   task_tracker_backup    read-only, for pg_dump. Optional: created only
#                          when BACKUP_DB_PASSWORD is set.
#
# Required env: PGHOST PGPORT PGDATABASE PGUSER PGPASSWORD (bootstrap),
# MIGRATOR_USER MIGRATOR_PASSWORD APP_DB_USER APP_DB_PASSWORD.
# Optional env: BACKUP_DB_USER BACKUP_DB_PASSWORD.
# Passwords are passed to psql as variables and quoted with :'...' —
# never interpolated by the shell into SQL.
set -eu

: "${PGHOST:?}" "${PGDATABASE:?}" "${PGUSER:?}" "${PGPASSWORD:?}"
: "${MIGRATOR_USER:?}" "${MIGRATOR_PASSWORD:?}"
: "${APP_DB_USER:?}" "${APP_DB_PASSWORD:?}"
PGPORT="${PGPORT:-5432}"
BACKUP_DB_USER="${BACKUP_DB_USER:-task_tracker_backup}"
BACKUP_DB_PASSWORD="${BACKUP_DB_PASSWORD:-}"
export PGPASSWORD

# Role/database identifiers come from deployment config; restrict them to
# plain lowercase identifiers so they can be used safely as psql :"ident".
for ident in "$PGDATABASE" "$MIGRATOR_USER" "$APP_DB_USER" "$BACKUP_DB_USER"; do
  case "$ident" in
    *[!a-z0-9_]* | [0-9]* | "")
      echo "db-init: invalid identifier: $ident" >&2
      exit 1
      ;;
  esac
done

psql -X -q -o /dev/null -v ON_ERROR_STOP=1 -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" -d "$PGDATABASE" \
  -v migrator_user="$MIGRATOR_USER" -v migrator_password="$MIGRATOR_PASSWORD" \
  -v app_user="$APP_DB_USER" -v app_password="$APP_DB_PASSWORD" \
  -v db_name="$PGDATABASE" <<'SQL'
-- Create roles if missing, then converge attributes + password every run
-- (password rotation = change the secret and re-run this job).
SELECT format('CREATE ROLE %I LOGIN', :'migrator_user')
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = :'migrator_user') \gexec
SELECT format('CREATE ROLE %I LOGIN', :'app_user')
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = :'app_user') \gexec

ALTER ROLE :"migrator_user" WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
  NOREPLICATION NOBYPASSRLS PASSWORD :'migrator_password';
ALTER ROLE :"app_user" WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
  NOREPLICATION NOBYPASSRLS PASSWORD :'app_password';

-- Database/schema access: nobody gets PUBLIC rights.
REVOKE ALL ON DATABASE :"db_name" FROM PUBLIC;
GRANT CONNECT ON DATABASE :"db_name" TO :"migrator_user", :"app_user";
REVOKE ALL ON SCHEMA public FROM PUBLIC;
GRANT USAGE, CREATE ON SCHEMA public TO :"migrator_user";
GRANT USAGE ON SCHEMA public TO :"app_user";

SELECT set_config('task.migrator_user', :'migrator_user', false);

-- Upgrade path: tables/sequences created by the old bootstrap-connected
-- app are handed to the migrator so future migrations can alter them.
DO $$
DECLARE r record;
BEGIN
  FOR r IN SELECT tablename FROM pg_tables
           WHERE schemaname = 'public' AND tableowner = current_user LOOP
    EXECUTE format('ALTER TABLE public.%I OWNER TO %I', r.tablename,
                   current_setting('task.migrator_user', true));
  END LOOP;
END $$;

-- Existing objects: app gets DML + sequence usage, nothing else.
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO :"app_user";
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO :"app_user";
REVOKE ALL ON ALL TABLES IN SCHEMA public FROM PUBLIC;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA public FROM PUBLIC;

-- Future objects created by migrations inherit the same grants.
ALTER DEFAULT PRIVILEGES FOR ROLE :"migrator_user" IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO :"app_user";
ALTER DEFAULT PRIVILEGES FOR ROLE :"migrator_user" IN SCHEMA public
  GRANT USAGE, SELECT ON SEQUENCES TO :"app_user";
SQL

if [ -n "$BACKUP_DB_PASSWORD" ]; then
  psql -X -q -o /dev/null -v ON_ERROR_STOP=1 -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" -d "$PGDATABASE" \
    -v backup_user="$BACKUP_DB_USER" -v backup_password="$BACKUP_DB_PASSWORD" \
    -v db_name="$PGDATABASE" <<'SQL'
SELECT format('CREATE ROLE %I LOGIN', :'backup_user')
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = :'backup_user') \gexec
ALTER ROLE :"backup_user" WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
  NOREPLICATION NOBYPASSRLS PASSWORD :'backup_password';
GRANT CONNECT ON DATABASE :"db_name" TO :"backup_user";
SET client_min_messages = warning; -- no notice when already granted
GRANT pg_read_all_data TO :"backup_user";
SQL
  echo "db-init: role $BACKUP_DB_USER (read-only) converged."
fi
echo "db-init: roles $MIGRATOR_USER (DDL) and $APP_DB_USER (DML) converged."
