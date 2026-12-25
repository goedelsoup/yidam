### `serve --http` goes on serving when it cannot accept a connection

**`yidam serve --http` no longer exits when it runs out of file descriptors (#2778).** One failed
`accept()` used to end the process with exit code 2, and every connection on it. It now writes a
line to stderr, waits a moment and tries again. A client that connects meanwhile waits in the queue,
and is answered once a descriptor is free. A client that leaves before it is accepted ends nothing
either.

The line starts `yidam: could not accept a connection:`. It is written once for each burst of the
same error, not once for each failure.

**What to do.** Look for that line if a supervisor restarted the server for you. The process no
longer exits, so there is no restart to alert on. A server that writes it needs a higher descriptor
limit. The server still exits 2 if the listener itself is gone.
