{{- define "task-tracker.name" -}}
{{- default .Chart.Name .Values.nameOverride | trunc 63 | trimSuffix "-" }}
{{- end }}

{{- define "task-tracker.fullname" -}}
{{- if .Values.fullnameOverride }}
{{- .Values.fullnameOverride | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- $name := default .Chart.Name .Values.nameOverride }}
{{- if contains $name .Release.Name }}
{{- .Release.Name | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- printf "%s-%s" .Release.Name $name | trunc 63 | trimSuffix "-" }}
{{- end }}
{{- end }}
{{- end }}

{{- define "task-tracker.chart" -}}
{{- printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" | trunc 63 | trimSuffix "-" }}
{{- end }}

{{- define "task-tracker.labels" -}}
helm.sh/chart: {{ include "task-tracker.chart" . }}
{{ include "task-tracker.selectorLabels" . }}
{{- if .Chart.AppVersion }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
{{- end }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end }}

{{- define "task-tracker.selectorLabels" -}}
app.kubernetes.io/name: {{ include "task-tracker.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end }}

{{- define "task-tracker.serviceAccountName" -}}
{{- if .Values.serviceAccount.create }}
{{- default (include "task-tracker.fullname" .) .Values.serviceAccount.name }}
{{- else }}
{{- default "default" .Values.serviceAccount.name }}
{{- end }}
{{- end }}

{{- define "task-tracker.image" -}}
{{- if .Values.image.digest }}
{{- printf "%s@%s" .Values.image.repository .Values.image.digest }}
{{- else }}
{{- printf "%s:%s" .Values.image.repository (.Values.image.tag | default .Chart.AppVersion) }}
{{- end }}
{{- end }}

{{- define "task-tracker.postgresImage" -}}
{{- if .Values.postgresql.image.digest }}
{{- printf "%s@%s" .Values.postgresql.image.repository .Values.postgresql.image.digest }}
{{- else }}
{{- printf "%s:%s" .Values.postgresql.image.repository .Values.postgresql.image.tag }}
{{- end }}
{{- end }}

{{- define "task-tracker.secretName" -}}
{{- if .Values.secrets.create }}
{{- include "task-tracker.fullname" . }}
{{- else }}
{{- required "secrets.existingSecret must name a pre-created Secret (or set secrets.create=true)" .Values.secrets.existingSecret }}
{{- end }}
{{- end }}

{{/*
Per-workload secret environment (least privilege):
- app/archive: APP_KEY + app-role DATABASE_URL (DML). No ADMIN_PASSWORD,
  no bootstrap/migrator credentials.
- migration: APP_KEY + migrator-role DATABASE_URL (DDL).
- seed: app env + ADMIN_PASSWORD (only workload that receives it).
Internal Postgres: DATABASE_URL is assembled from the role username plus
the role password Secret via dependent-environment expansion $(VAR) —
role passwords must therefore be URL-safe. External Postgres: URLs are
taken verbatim from the Secret (DATABASE_URL = app role,
MIGRATOR_DATABASE_URL = migrator role).
*/}}
{{- define "task-tracker.appKeyEnv" -}}
- name: APP_KEY
  valueFrom:
    secretKeyRef:
      name: {{ include "task-tracker.secretName" . }}
      key: {{ .Values.secrets.keys.appKey }}
{{- end }}

{{- define "task-tracker.appSecretEnv" -}}
{{ include "task-tracker.appKeyEnv" . }}
{{- if .Values.postgresql.enabled }}
- name: APP_DB_PASSWORD
  valueFrom:
    secretKeyRef:
      name: {{ include "task-tracker.secretName" . }}
      key: {{ .Values.secrets.keys.appDbPassword }}
- name: DATABASE_URL
  value: "postgres://{{ .Values.postgresql.auth.appUsername }}:$(APP_DB_PASSWORD)@{{ include "task-tracker.fullname" . }}-postgres:5432/{{ .Values.postgresql.auth.database }}"
{{- else }}
- name: DATABASE_URL
  valueFrom:
    secretKeyRef:
      name: {{ include "task-tracker.secretName" . }}
      key: {{ .Values.secrets.keys.databaseUrl }}
{{- end }}
{{- end }}

{{- define "task-tracker.migrationSecretEnv" -}}
{{ include "task-tracker.appKeyEnv" . }}
{{- if .Values.postgresql.enabled }}
- name: MIGRATOR_PASSWORD
  valueFrom:
    secretKeyRef:
      name: {{ include "task-tracker.secretName" . }}
      key: {{ .Values.secrets.keys.migratorPassword }}
- name: DATABASE_URL
  value: "postgres://{{ .Values.postgresql.auth.migratorUsername }}:$(MIGRATOR_PASSWORD)@{{ include "task-tracker.fullname" . }}-postgres:5432/{{ .Values.postgresql.auth.database }}"
{{- else }}
- name: DATABASE_URL
  valueFrom:
    secretKeyRef:
      name: {{ include "task-tracker.secretName" . }}
      key: {{ .Values.secrets.keys.migratorDatabaseUrl }}
{{- end }}
{{- end }}

{{- define "task-tracker.seedSecretEnv" -}}
{{ include "task-tracker.appSecretEnv" . }}
- name: ADMIN_PASSWORD
  valueFrom:
    secretKeyRef:
      name: {{ include "task-tracker.secretName" . }}
      key: {{ .Values.secrets.keys.adminPassword }}
{{- end }}

{{/* Pod-level security context for app workloads (uid/gid 10001 in image). */}}
{{- define "task-tracker.podSecurityContext" -}}
runAsNonRoot: true
runAsUser: 10001
runAsGroup: 10001
fsGroup: 10001
seccompProfile:
  type: RuntimeDefault
{{- end }}

{{- define "task-tracker.containerSecurityContext" -}}
allowPrivilegeEscalation: false
readOnlyRootFilesystem: true
runAsNonRoot: true
runAsUser: 10001
runAsGroup: 10001
capabilities:
  drop: [ALL]
seccompProfile:
  type: RuntimeDefault
{{- end }}

{{/* Writable mounts that make readOnlyRootFilesystem work. */}}
{{- define "task-tracker.volumeMounts" -}}
- name: storage
  mountPath: /app/storage
- name: tmp
  mountPath: /tmp
{{- end }}

{{- define "task-tracker.volumes" -}}
- name: storage
{{- if .Values.persistence.enabled }}
  persistentVolumeClaim:
    claimName: {{ include "task-tracker.fullname" . }}-storage
{{- else }}
  emptyDir:
    sizeLimit: 512Mi
{{- end }}
- name: tmp
  emptyDir:
    medium: Memory
    sizeLimit: 64Mi
{{- end }}

{{/*
Command for a one-off Job, tried again every 5 seconds. A fresh pod often
cannot reach PostgreSQL right away: the server may still be starting, and
some network plugins (k3s among them) refuse a pod's connections until its
NetworkPolicy is in place. All commands run this way are idempotent.
Usage: include "task-tracker.retry" (dict "command" "migrate --force" "attempts" 30)
*/}}
{{- define "task-tracker.retry" -}}
command: ["/bin/sh", "-c"]
args:
  - |
    for i in $(seq 1 {{ .attempts }}); do
      /app/task-tracker {{ .command }} && exit 0
      echo "{{ .command }}: attempt $i failed; retrying in 5s"
      sleep 5
    done
    echo "{{ .command }}: gave up after {{ .attempts }} attempts" >&2
    exit 1
{{- end }}
