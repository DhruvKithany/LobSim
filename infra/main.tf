# Architecture documentation ONLY — NEVER applied.
# Public demo runs at $0 on GitHub Pages (client-side WASM + static JSON reports).
# Validated in CI via `terraform fmt -check` and `terraform validate` (without backend init).

terraform {
  required_version = ">= 1.6.0"
}

variable "environment" {
  type        = string
  description = "Deployment environment label (documentation only)."
  default     = "static-gh-pages"
}

variable "api_port" {
  type        = number
  description = "Local API container port."
  default     = 8080
}

output "deployment_topology" {
  value = {
    mode        = var.environment
    public_host = "github-pages-static-cdn"
    compute     = "client-side-wasm-web-worker"
    local_api   = "docker-compose-port-${var.api_port}"
    monthly_usd = 0
  }
}
