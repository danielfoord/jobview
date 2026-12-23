# The Google side of "Sign in with Google" for backups. How to use it: README.md, "Google Drive".
#
# Google has no API for the sign-in page or for a client of the type "Desktop app", so no OpenTofu provider can make
# those two. The outputs link to where they are made by hand, once.

terraform {
  required_version = ">= 1.8"
  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 8.0"
    }
  }
}

# Signs in with `gcloud auth application-default login`.
provider "google" {}

variable "project_id" {
  description = "A new id, unlike any other Google Cloud project in the world: 6 to 30 small letters, digits and hyphens."
  type        = string

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{4,28}[a-z0-9]$", var.project_id))
    error_message = "6 to 30 small letters, digits and hyphens, starting with a letter and not ending with a hyphen."
  }
}

variable "org_id" {
  description = "The number of your Google Cloud organisation. Leave it out for a personal account, which has none."
  type        = string
  default     = null
}

resource "google_project" "jobview" {
  name       = "JobView"
  project_id = var.project_id
  org_id     = var.org_id

  # Without the project nobody can sign in, so no backup could be reached. To delete it, change this first.
  deletion_policy = "PREVENT"
}

resource "google_project_service" "drive" {
  project            = google_project.jobview.project_id
  service            = "drive.googleapis.com"
  disable_on_destroy = false
}

output "by_hand" {
  description = "What is left to do in the browser, in this order."
  value = {
    "1_sign_in_page" = "https://console.cloud.google.com/auth/branding?project=${google_project.jobview.project_id}"
    "2_publish"      = "https://console.cloud.google.com/auth/audience?project=${google_project.jobview.project_id}"
    "3_client"       = "https://console.cloud.google.com/auth/clients/create?project=${google_project.jobview.project_id}"
  }
}
