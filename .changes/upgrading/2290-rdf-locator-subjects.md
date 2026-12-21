### RDF export renders locators when `public_base` is declared

`export --format rdf` now names each node `<public_base>/node/<class>/<name>` when `.yidam/config.toml` declares a top-level `public_base`.
Without one, subjects stay `urn:yidam:` names, byte for byte as before.

A corpus that declares `public_base` gets new subjects on its next export.
Triples already loaded into a store under the old `urn:yidam:` names no longer match.
Reload the store, or add `owl:sameAs` links, if anything points at them.

A dependency's node keeps its `urn:yidam:` name, because the lock records no base for it.
The corpus's own dataset subject also stays a `urn:yidam:` name.
A `public_base` that is not an absolute `http` or `https` URL now refuses the export.
See [Configuration](configuration.md#public_base).
