### The cluster image is `ghcr.io/rigpai/yidam-cluster`

**This affects anyone who runs yidam in a cluster (#3278).** The image moved with the repository in
`cli/v0.39.0`, from `ghcr.io/goedelsoup/yidam-cluster`. GitHub does not redirect an image. The old
address keeps every version up to 0.38.0, so a cluster that uses one keeps running. It gets no version
after that.

**What to do.** Change the address in `[cluster] image`, in any `--image` you pass, and in manifests you
generated or copied from the overlays. The new address starts at 0.39.0. For an image at the
old address, `gh attestation verify` still needs `--owner goedelsoup`.
