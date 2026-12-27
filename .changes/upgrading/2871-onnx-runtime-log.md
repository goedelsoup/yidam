### `serve --http` answers a search while nobody reads what ONNX Runtime logs

**A full stderr no longer stops a search under `ORT_LOG` (#2871).** ONNX Runtime embeds a query, and
has a log of its own. With `ORT_LOG=info` or `verbose`, it wrote to stderr during the search. On a
pipe that nobody reads, that search never got its answer.

`yidam serve --http` now takes those lines and writes them as it writes its own. Each starts with
`onnxruntime:`, then its level. The time and the process that macOS put before each line are gone.

`ORT_LOG` is read exactly, with no spaces removed, as every other command has it. At the default
level nothing changes. Every other command still leaves ONNX Runtime its own log.

**What to do.** Nothing, unless something matches those lines.
