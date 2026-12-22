# Desktop and headless MCP

FLUVI v2 starts a local MCP Streamable HTTP server when you open the app.
No map file or account is necessary. Open **Map Constructor → MCP Connections**
and select **Copy URL**. In your harness, add a Streamable HTTP MCP server with
the copied URL: `http://127.0.0.1:43489/mcp`.

1. Connect the harness. Its session appears in **MCP Connections**.
2. For that session, select **Allow map access**. The harness can now use
   `map_snapshot` to read the live simulation, including accepted unsaved
   changes. `backend_capabilities` reports the number shown in the FLUVI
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

To let a client discard unsaved edits, select **Allow replacement of the
visible map** for that session. This permission is independent of read access.
Only `workspace_replace` can replace the desktop map. It uses the same reset
as New and Open. Clear the checkbox to revoke permission.

## Isolated map

Run the same executable with `--headless`. Keep standard input open. Connect
the harness to the private Streamable HTTP URL printed on standard output.
Anyone with that URL on the machine can read and replace this process's map.
Each launch gets a separate URL and a blank paused map. No window, display,
or account is required. Close standard input to stop the process. Disconnecting
a client leaves both processes running. The fixed desktop URL always refers
to the visible workspace.

Both modes expose the same tools. Check `backend_capabilities` for `backend`,
`mapReadGranted`, and `replaceGranted`. Use these arguments:

| Tool | Backend | Arguments |
| --- | --- | --- |
| `backend_capabilities`, `map_snapshot` | Both | `{}` |
| `project_new` | Headless | `{}` |
| `project_import` | Headless | `{"mapJson":"{\"calles\":[]}"}` |
| `workspace_replace` | Desktop | `{"source":"blank"}` or `{"source":"import","mapJson":"{\"calles\":[]}"}` |

Pass the project JSON text (up to 16 MiB) in `mapJson`. FLUVI validates it
before replacement. A successful replacement returns `saved: false`.
Errors have `isError: true` and a structured `code` and `message`.
FLUVI has no MCP tool to read, save, overwrite, or delete project files.
Grants apply to FLUVI operations. They do not control other tools in the harness.
Both servers listen only on `127.0.0.1` and reject browser origins.

`map_snapshot` reports street geometry, vehicle positions, parking capacity
and occupancy, and the full available metric history in time order. Scope
indices to `mapSession` and `revision`. Discard them after replacement or
a geometry revision. `editRevision` also tracks simulation edits such as a
generation override. Normal ticks advance `tick` without changing these
revisions. Use all four fields to identify the captured state.

## Verification

- `cargo nextest run --locked -p ca-app --test mcp_desktop` checks the public MCP
  interface with the reusable client in `crates/ca-app/tests/support/mcp_client.rs`.
  The test reads geometry after edits through the same `MapSession` used by the
  desktop. It also starts the headless executable and checks both endpoints.
- The desktop release workflow starts the packaged native executable on Linux
  x64, Windows x64, macOS x64, and macOS arm64. It runs both modes together,
  creates a headless project, and checks the desktop URL. It verifies that an
  unapproved client cannot read or replace the visible map. The window must
  continue after disconnection and the listener must close at exit.
- Check external harnesses manually. Record each harness version with the
  result. This release check does not establish harness compatibility.
