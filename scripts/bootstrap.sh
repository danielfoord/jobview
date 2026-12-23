#!/bin/sh
# Applies infra/bootstrap, which GitHub Actions can't do itself. A person runs it, once and whenever that changes:
#   devbox run bootstrap <billing account>
# OpenTofu shows what it will make and asks before it does. An organisation: export TF_VAR_org_id first.
set -eu
cd "$(dirname "$0")/../infra/bootstrap"

fail() { echo "error: $1" >&2; exit 1; }
for tool in gcloud gh; do command -v $tool > /dev/null || fail "$tool isn't installed."; done
gcloud auth print-access-token > /dev/null 2>&1 || fail "sign in first: gcloud auth login"
gcloud auth application-default print-access-token > /dev/null 2>&1 || fail "sign in for OpenTofu first: gcloud auth application-default login"
[ $# -eq 1 ] || { gcloud billing accounts list; fail "give one of these billing accounts: devbox run bootstrap XXXXXX-XXXXXX-XXXXXX"; }
export TF_VAR_billing_account="$1"

bucket=$(sed -n 's/^  project *= "\(.*\)"$/\1/p' main.tf)-tofu-state
# The state belongs in a bucket that the first run makes: that run keeps it here, then moves it there. A first run that
# stopped halfway left a state here. Anything but a bucket that isn't there is a real error.
first=false
if [ -f terraform.tfstate ]; then
  first=true
elif ! said=$(gcloud storage buckets describe "gs://$bucket" 2>&1); then
  case "$said" in
    *404* | *"not found"* | *"does not exist"*) first=true ;;
    *) fail "$said" ;;
  esac
fi
if [ "$first" = true ]; then
  printf 'terraform {\n  backend "local" {}\n}\n' > backend_override.tf
  tofu init -input=false -reconfigure
  tofu apply
  rm backend_override.tf
  tofu init -input=false -migrate-state -force-copy
  rm -f terraform.tfstate terraform.tfstate.backup
else
  tofu init -input=false
  tofu apply
fi

# Where the workflow signs in. Not a secret. Until it is set, the workflow only checks the files.
gh variable set GOOGLE_WIF_PROVIDER --body "$(tofu output -raw workload_identity_provider)"
echo "Done. GitHub Actions can apply infra/google now: gh workflow run tofu.yml"
