### Requests to S3, S3 Vectors, STS and the GitHub App API follow fewer redirects

**A redirect from S3, S3 Vectors or STS is no longer followed.** This covers vaults, drafts, the remote
index and the role a web identity assumes. One from the GitHub App API is followed only when scheme,
host and port are unchanged. Before, up to ten were followed, to any address.

Any other redirect is an error. It names the address asked, and the scheme, host and port the
redirect points at. It is not retried. For a bucket in another region, it also names the region S3 gives.

**What to do.** Nothing, unless a command now reports such a redirect. For a bucket in another region,
set the vault's `region`. Otherwise set the endpoint to the address the service answers at:

- the vault's or the remote index's `endpoint`
- `AWS_ENDPOINT_URL_STS`
- `--github-api`, for a GitHub App
