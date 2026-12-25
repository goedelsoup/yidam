### A bundle of an unknown `bundle_version` is refused

`yidam` now checks `bundle_version` when it unpacks a bundle. A value other than `"1"` is refused, and the message names it. Every bundle written so far says `"1"`, so each still loads. See [sharing derivations](sharing-derivations.md).

The two parity `VERSION` files are deleted, because nothing read them. They were `yidam/sdks/parity/VERSION` and `yidam/domains/parity/VERSION`.
