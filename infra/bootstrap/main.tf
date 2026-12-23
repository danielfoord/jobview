# What GitHub Actions needs before it can apply ../google: the Google Cloud project, the bucket with OpenTofu's state,
# and the two identities that .github/workflows/tofu.yml runs as. Those can't change any of this, so a person applies
# it, once and whenever this file changes: `devbox run bootstrap`. How to use it: README.md, "Google Drive".

terraform {
  required_version = ">= 1.8"
  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 8.0"
    }
  }

  # In the bucket made below. The first time it doesn't exist yet: see scripts/bootstrap.sh.
  backend "gcs" {
    bucket = "${local.project}-tofu-state"
    prefix = "bootstrap"
  }
}

# Signs in with `gcloud auth application-default login`.
provider "google" {}

locals {
  # Also in ../google/main.tf. No other Google Cloud project in the world may have it.
  project    = "danielfoord-jobview"
  repository = "danielfoord/jobview"
  workflow   = "${local.repository}/.github/workflows/tofu.yml"
}

variable "billing_account" {
  description = "Google wants one for the bucket, though a few kilobytes cost next to nothing. `gcloud billing accounts list` shows yours."
  type        = string
}

variable "org_id" {
  description = "The number of your Google Cloud organisation. Leave it out for a personal account, which has none."
  type        = string
  default     = null
}

resource "google_project" "jobview" {
  name            = "JobView"
  project_id      = local.project
  org_id          = var.org_id
  billing_account = var.billing_account

  # Without the project nobody can sign in, so no backup could be reached. To delete it, change this first.
  deletion_policy = "PREVENT"
}

resource "google_project_service" "needed" {
  for_each = toset([
    "cloudresourcemanager.googleapis.com",
    "iam.googleapis.com",
    "iamcredentials.googleapis.com",
    "serviceusage.googleapis.com",
    "storage.googleapis.com",
    "sts.googleapis.com",
  ])
  project            = google_project.jobview.project_id
  service            = each.value
  disable_on_destroy = false
}

resource "google_storage_bucket" "state" {
  project                     = google_project.jobview.project_id
  name                        = "${local.project}-tofu-state"
  location                    = "europe-west2"
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"

  # A state that was spoiled can be put back by hand.
  versioning {
    enabled = true
  }
  lifecycle_rule {
    condition {
      num_newer_versions = 20
      with_state         = "ARCHIVED"
    }
    action {
      type = "Delete"
    }
  }

  depends_on = [google_project_service.needed]
}

# GitHub proves which workflow is running, so there is no key to keep or to lose.
resource "google_iam_workload_identity_pool" "github" {
  project                   = google_project.jobview.project_id
  workload_identity_pool_id = "github"
  display_name              = "GitHub Actions"
  depends_on                = [google_project_service.needed]
}

resource "google_iam_workload_identity_pool_provider" "tofu" {
  project                            = google_project.jobview.project_id
  workload_identity_pool_id          = google_iam_workload_identity_pool.github.workload_identity_pool_id
  workload_identity_pool_provider_id = "tofu"
  display_name                       = "tofu.yml"
  attribute_mapping = {
    "google.subject"             = "assertion.sub"
    "attribute.repository"       = "assertion.repository"
    "attribute.job_workflow_ref" = "assertion.job_workflow_ref"
  }
  # GitHub's tokens for any other repository or workflow are refused.
  attribute_condition = "assertion.repository == '${local.repository}' && assertion.job_workflow_ref.startsWith('${local.workflow}@')"
  oidc {
    issuer_uri = "https://token.actions.githubusercontent.com"
  }
}

locals {
  callers = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}"
  identities = {
    # Reads only. Any run of the workflow, for pull requests too.
    planner = {
      caller  = "${local.callers}/attribute.repository/${local.repository}"
      project = ["roles/serviceusage.serviceUsageViewer", "roles/serviceusage.serviceUsageConsumer"]
      state   = "roles/storage.objectViewer"
    }
    # Switches APIs on and off, and nothing else. Only the workflow as it is on main.
    applier = {
      caller  = "${local.callers}/attribute.job_workflow_ref/${local.workflow}@refs/heads/main"
      project = ["roles/serviceusage.serviceUsageAdmin"]
      state   = "roles/storage.objectAdmin"
    }
  }
}

resource "google_service_account" "tofu" {
  for_each     = local.identities
  project      = google_project.jobview.project_id
  account_id   = "tofu-${each.key}"
  display_name = "OpenTofu ${each.key} (tofu.yml)"
  depends_on   = [google_project_service.needed]
}

resource "google_service_account_iam_member" "github" {
  for_each           = local.identities
  service_account_id = google_service_account.tofu[each.key].name
  role               = "roles/iam.workloadIdentityUser"
  member             = each.value.caller
}

resource "google_project_iam_member" "tofu" {
  for_each = merge([for name, i in local.identities : { for role in i.project : "${name} ${role}" => { name = name, role = role } }]...)
  project  = google_project.jobview.project_id
  role     = each.value.role
  member   = google_service_account.tofu[each.value.name].member
}

resource "google_storage_bucket_iam_member" "tofu" {
  for_each = local.identities
  bucket   = google_storage_bucket.state.name
  role     = each.value.state
  member   = google_service_account.tofu[each.key].member
}

output "workload_identity_provider" {
  value = google_iam_workload_identity_pool_provider.tofu.name
}
