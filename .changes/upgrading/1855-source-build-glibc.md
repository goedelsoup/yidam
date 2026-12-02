### `yidam-build-source` leaves out `vector-read` on glibc below 2.39

**`mise run yidam-build` now compiles the keyword set on a Linux host with glibc below 2.39 (#1855).**

Before, a source build compiled the default set on every host.
That set includes `vector-read`, which links ONNX Runtime's prebuilt.
The prebuilt needs glibc 2.38 and a newer libstdc++, so an older host probably could not link it.
Now the task reads the host's glibc and builds the default set without `vector-read` below 2.39.
It prints one notice saying so, and retrieval from that binary is keyword-only.

A repository whose `[build] features` asks for `vector-read` gets a warning and no change.
That includes `index` and `full`, which pull it in.
The task still compiles exactly what was asked for.
A host with glibc 2.39 or newer, a musl host and macOS build as before.

You get this the next time you re-vendor.
