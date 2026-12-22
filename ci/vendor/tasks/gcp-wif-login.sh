#!/bin/sh

# Log gcloud in as a Google service account through Concourse Workload
# Identity Federation, so the task needs no service-account key.
#
# Required environment:
#   GCP_OIDC_TOKEN       ((concourse-gcp-wif:token)), from the idtoken var
#                        source declared by gcp_wif_var_source()
#   GCP_SERVICE_ACCOUNT  email of the service account to act as. It must grant
#                        roles/iam.workloadIdentityUser to this Concourse job.
#
# Concourse mints a fresh token for every step, so call this once near the
# start of each task that talks to Google Cloud.

set -eu

: "${GCP_OIDC_TOKEN:?GCP_OIDC_TOKEN is not set}"
: "${GCP_SERVICE_ACCOUNT:?GCP_SERVICE_ACCOUNT is not set}"

wif_provider="projects/86918062699/locations/global/workloadIdentityPools/concourse/providers/concourse-oidc"

umask 077
dir="$(mktemp -d)"

# printenv keeps the token out of the trace when the caller runs with `set -x`.
printenv GCP_OIDC_TOKEN > "${dir}/oidc-token"

cat > "${dir}/credentials.json" <<JSON
{
  "type": "external_account",
  "audience": "//iam.googleapis.com/${wif_provider}",
  "subject_token_type": "urn:ietf:params:oauth:token-type:jwt",
  "token_url": "https://sts.googleapis.com/v1/token",
  "service_account_impersonation_url": "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/${GCP_SERVICE_ACCOUNT}:generateAccessToken",
  "credential_source": { "file": "${dir}/oidc-token" }
}
JSON

gcloud auth login --cred-file="${dir}/credentials.json" --quiet
