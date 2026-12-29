### An S3 vault reuses its connections, and the root store is read once

**Nothing to do for a command (#2716).** `vault push`, `vault pull` and the rest opened a new
connection for each request. Each one also read the operating system's root certificates again.

A command now reads the certificates once and reuses its connections. A push of 100 small
artifacts to a local listener on macOS went from 21 seconds to 0.3. A retry still opens a new
connection.

Restart a running `yidam serve` after you add a certificate to the operating system's store. A
draft left in an S3 vault used to pick up the new certificate without a restart.
