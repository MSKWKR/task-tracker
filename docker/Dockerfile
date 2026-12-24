# PostgreSQL as this project runs it: the official image with current Alpine
# packages, plus the role, backup and restore scripts.
#
# - gosu is removed. It only serves to drop from root at start, its Go runtime
#   carries dozens of medium+ findings, and every service here starts as the
#   postgres user (70) to begin with.
# - The scripts are part of the image rather than bind-mounted, so they work
#   whatever file permissions the checkout has.
ARG POSTGRES_IMAGE=postgres:18.7-alpine@sha256:8b91ad9fee480dd9c050dd82285299bd6922db2a7cf19afb00fdb936ec561ce5
FROM ${POSTGRES_IMAGE}
RUN apk upgrade --no-cache \
 && rm /usr/local/bin/gosu \
 && install -d -o 70 -g 70 -m 0700 /backups
COPY --chmod=0555 db-init.sh backup.sh restore.sh /usr/local/bin/
USER 70:70
