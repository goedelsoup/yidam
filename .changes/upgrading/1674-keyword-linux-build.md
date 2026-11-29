### A prebuilt binary for glibc 2.35 to 2.38

**Each release carries a keyword build of both Linux targets, which needs glibc 2.35 (#1674).**

The default Linux build needs glibc 2.39, so Debian 12, Ubuntu 22.04 and RHEL 9 had to build from source.
The new asset is `yidam-<version>-<target>-keyword.tar.gz`, with its own `.sha256`.
It is the default set without `vector-read`, so retrieval is keyword-only and `index-build` is absent.
`install.sh` now reads the host's glibc version and picks the build.
On glibc 2.39 or newer it installs the default build, as before.
On glibc 2.35 to 2.38 it installs the keyword build, and says so.
Below glibc 2.35 it refuses, and names the floor.
A host whose C library is not glibc gets the default build, as before.
Homebrew, mise and binstall still fetch only the default build, so each needs glibc 2.39.
A release cut before this one has no keyword build, so pinning one with `YIDAM_VERSION` fails on older glibc.
See [Installation](installation.md#check-which-build-you-have) for what the keyword build lacks.
