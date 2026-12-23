# The Google side of "Sign in with Google" for backups. How to use it: README.md, "Google Drive".
#
# GitHub Actions applies it when a change is merged: .github/workflows/tofu.yml. The project itself, and what the
# workflow may do in it, are in ../bootstrap.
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

  backend "gcs" {
    bucket = "${local.project}-tofu-state"
    prefix = "google"
  }
}

provider "google" {}

locals {
  # Also in ../bootstrap/main.tf, which makes it.
  project = "danielfoord-jobview"
}

resource "google_project_service" "drive" {
  project            = local.project
  service            = "drive.googleapis.com"
  disable_on_destroy = false
}

output "by_hand" {
  description = "What is left to do in the browser, in this order."
  value = {
    "1_sign_in_page" = "https://console.cloud.google.com/auth/branding?project=${local.project}"
    "2_publish"      = "https://console.cloud.google.com/auth/audience?project=${local.project}"
    "3_client"       = "https://console.cloud.google.com/auth/clients/create?project=${local.project}"
  }
}
