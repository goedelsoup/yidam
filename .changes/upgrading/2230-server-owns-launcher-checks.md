### The server now owns the plugin launcher's checks

`yidam serve --mcp` refuses a directory that is not a corpus. Its refusal names `YIDAM_ROOT` when that variable chose the directory. The server also reads `YIDAM_SERVE_TOOLS` as `--tools`, so every MCP client can limit the served tools. The plugin's `serve.sh` finds the binary and still passes that variable as `--tools`. A client that starts the server in a non-corpus project now sees the refusal from the server. Disable the server for that project, or remove it from the client's configuration there.
