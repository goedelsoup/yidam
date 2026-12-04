---
pin: e2aa2d38
node: compute-instance/api-host
status: open
---
# Is `checkout-api` the public API that `api-host` runs?

The inventory describes `api-host` as "the host the public API runs on". The incident record
never names a host, and `checkout-api` is not the only service here a reader would call public.

If it is the same service, the March timeouts happened on an `m6i.large` in `eu-west-1b`, and
the origin load the review describes can be read against a machine type rather than a guess.
If it is not, nothing in either corpus says where `checkout-api` runs.

Asked against the inventory as it stood at the pin. The answer is the inventory's to give: no
edge in this corpus may point at `api-host`, whatever it turns out to be.
