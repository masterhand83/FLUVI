# Desktop MCP

FLUVI v2 starts a local MCP Streamable HTTP server when you open the app.
No map file or account is necessary. Open **Map Constructor → MCP Connections**
and select **Copy URL**. In your harness, add a Streamable HTTP MCP server with
the copied URL: `http://127.0.0.1:43489/mcp`.

1. Connect the harness. Its session appears in **MCP Connections**.
2. For that session, select **Allow map access**. The harness can now use
   `map_snapshot` to read street geometry and lane settings, including accepted
   unsaved changes. `backend_capabilities` reports the number shown in the FLUVI
   panel and whether that session has access.
3. Clear **Allow map access** to block the next map request from that session.
   Client names come from the harness. A new session needs a new grant, even if
   it has the same name. Keep the same URL when you reconnect.

**Close map** clears the working map and leaves MCP running. Quitting FLUVI
closes the listener and invalidates all sessions. The client must initialize a
new session after FLUVI restarts.

If the port is in use, you can continue to edit the map. Close the other FLUVI
instance or the app that holds the port. Then select **Retry** in MCP
Connections. FLUVI does not choose a different port or send requests to another
workspace.

The server listens only on `127.0.0.1` and does not accept browser origins.
Desktop MCP only reads the working map. It has no project-file operations.
Grants apply to FLUVI operations. They do not control other tools in the harness.

## Verification

- `cargo nextest run --locked -p ca-app --test mcp_desktop` checks the public MCP
  interface with the reusable client in `crates/ca-app/tests/support/mcp_client.rs`.
  The test reads geometry after edits through the same `MapSession` used by the
  desktop. This checks the operation boundary without requiring a window.
- The desktop release workflow starts the packaged native executable on Linux
  x64, Windows x64, macOS x64, and macOS arm64. It initializes MCP, discovers
  tools, verifies that an unapproved client cannot read the map, and checks that
  the listener closes at exit. The existing windowed smoke checks still apply.
- Check external harnesses manually. Record each harness version with the
  result. This release check does not establish harness compatibility.
