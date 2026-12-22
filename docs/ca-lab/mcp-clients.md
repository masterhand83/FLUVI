# Connect a local client to FLUVI v2

Open the installed FLUVI v2 app from the desktop. The app starts its own
Streamable HTTP endpoint. Run the client on the same computer. A remote
agent's `127.0.0.1` points to its own machine. Do not start a second server,
use a bridge or expose the port to the network.

## Manual test results

Linux, 2026-12-22. The versions below come from local package or executable
paths. The available desktop session used `target/debug/ca-app` (0.2.0).
The system FLUVI package was 1.0.0. No installed v2 desktop was identified.
**All installed-app checks remain unverified**, including startup, grants,
visible experiments, reconnect, quit, restart and windowless operation.

| Client | Installed version | Additional observations |
| --- | --- | --- |
| OpenCode | 2.6.6 | Partial check with the running development build. See below. |
| Claude Code | 2.1.354 | Unverified. Client not running. |
| Codex CLI | 0.171.0 | Unverified. Client not running. |
| Google Antigravity IDE | 1.23.2-1776332190 | Unverified. Client not running. |

OpenCode already had a direct loopback configuration. The desktop process
held port 43489. OpenCode listed 29 tools. `backend_capabilities` reported
desktop session 1 with all grants active. A viewport PNG (893 × 669) and
its linked snapshot showed IPN / Zacatenco at tick 100, revision 17, with
85 streets. A second PNG showed the background change to `#123456`.
A live snapshot confirmed restoration of `sky` at tick 100. The native
window was not observed directly.

To preserve the paused simulation, the check used an isolated one-run
batch with seed 42, street 0, clock `[1,8,0,0]` and fill probability 0.05.
Status went from running to completed. The result had 60 samples over
120 seconds. The JSON opened at the reported location
`~/Downloads/exports/opencode-16-9e313f20.json` (home path abbreviated).
Its job ID and sample count matched. The last sample matched the result:
0 vehicles and 0% density at 120 seconds. A separate 10,000-tick batch
showed 203 ticks in progress. Cancellation and the next status both
reported `cancelled`, 623 ticks and `complete: false`.

## Configure one client

The examples use the URL shown by FLUVI. Merge the entry into the existing
configuration once. Keep the other servers. If the client starts first,
open FLUVI, check **MCP Connections** and use the retry step for that client.
For a port conflict, close the conflicting app and select **Retry** in FLUVI
first. A cached tool list cannot confirm a connection. Call
`backend_capabilities` and match `sessionNumber` to the panel before each
grant. See [permissions](#permissions-and-files).

### OpenCode v2

1. In FLUVI, select **Map Constructor → MCP Connections → Copy URL**.
2. Paste the URL into `~/.config/opencode/opencode.jsonc` (or the existing
   `opencode.json`). Save the file.

   ```json
   {"mcp":{"servers":{"fluvi":{"type":"remote","url":"http://127.0.0.1:43489/mcp"}}}}
   ```

3. Open `/mcps`. Select `fluvi` and connect. Allow the matching session
   in FLUVI. To retry, disconnect and connect again in `/mcps`.
   Check the session number again and grant access to the new session.

[OpenCode MCP servers](https://opencode.ai/docs/mcp-servers)

### Claude Code

1. In FLUVI, select **Map Constructor → MCP Connections → Copy URL**.
2. In a private test project, paste the URL in `.mcp.json` at the project
   root. This file applies to the project and can be shared if committed.

   ```json
   {"mcpServers":{"fluvi":{"type":"http","url":"http://127.0.0.1:43489/mcp"}}}
   ```

3. Open Claude Code in that project. Approve the project server when
   prompted. Select `fluvi` in `/mcp` and grant the matching session access
   in FLUVI. To retry, select **Reconnect** there in `/mcp`. If disabled,
   enable it first. Grant access again in FLUVI for a new session.

[Claude Code MCP](https://code.claude.com/docs/en/mcp)

### Codex CLI

1. In FLUVI, select **Map Constructor → MCP Connections → Copy URL**.
2. Add this table to `~/.codex/config.toml` and paste the copied URL:

   ```toml
   [mcp_servers.fluvi]
   url = "http://127.0.0.1:43489/mcp"
   ```

3. Open Codex and inspect `fluvi` with `/mcp`. Grant the matching session
   access in FLUVI. To disconnect, exit the local Codex client. To retry,
   reopen it with the saved configuration, check `/mcp` and grant the new
   session access in FLUVI.

[Codex MCP](https://developers.openai.com/codex/mcp/) ·
[CLI commands](https://developers.openai.com/codex/cli/slash-commands/)

### Google Antigravity IDE

1. In FLUVI, select **Map Constructor → MCP Connections → Copy URL**.
2. In the IDE agent panel, select **… → MCP Servers → Manage MCP Servers
   → View raw config**. Paste the URL into `mcp_config.json` and save:

   ```json
   {"mcpServers":{"fluvi":{"serverUrl":"http://127.0.0.1:43489/mcp"}}}
   ```

3. Check `fluvi` in **Manage MCP Servers**. Grant the matching session
   access in FLUVI. To retry, disable and enable the server or reopen the
   IDE with the saved configuration. Check the session and renew grants.

[Google Antigravity MCP](https://antigravity.google/docs/mcp)

## Permissions and files

- In **MCP Connections**, select **Allow map access** to read unsaved
  data and capture images. Enable changes to map presentation for the edit.
  Allow control of playback, time, traffic and weather for experiments.
  Check `mapReadGranted`, `networkEditGranted` and `executionGranted`.
- Select **Allow exports to a folder…** and choose an empty research
  folder outside the project. Check `exportGranted`. Supply a new file name
  only. FLUVI returns the absolute path. If the name exists, use another.
  Results can include the entire map and scenario.
- Leave map replacement and scenario library writes off. Replacement can
  discard unsaved work. MCP map edits change memory. Use the desktop Save
  dialog to update a project file. Native dialogs can replace files.
  **FLUVI permissions do not restrict the client's own file or shell tools.**
  Set their permissions separately.
- Revoke grants in the panel after the test. Disconnecting does not cancel
  a job. Keep its ID, reconnect and check status. Retrieve results before
  starting another job or quitting FLUVI. Process exit discards in-memory
  jobs and results. Exported files remain.

## Manual checks for each version

Record the date, OS, client and FLUVI versions, installation source and
configuration scope. Use a disposable map with a street. Start each client
by hand. Use only its FLUVI tools for the requests. Record each step as
passed, failed (include the error) or unverified. If the version cannot
connect directly, record **unsupported for this workflow** and the reason.

1. Discover the tools. Check `backend: desktop` and `renderingAvailable:
   true`. Before granting read access, confirm `map_snapshot` is denied.
   Grant access and inspect the map name, streets, tick and revision.
2. Pause playback. Use the latest `mapSession` and `revision` for each
   change. Send `map_presentation` with `change` set to
   `{"type":"background","color":"#123456"}`. Watch the desktop change.
   Leave the map unsaved. Call `map_capture` with `{"view":"viewport"}`.
   View the PNG. Pass its `observationId` to `map_snapshot` and compare
   the session, revision, tick and background.
3. **A seeded desktop start clears traffic and chart history.** Call
   `experiment_start` with a fresh session and revision from the map:

   ```json
   {"mapSession":"<mapSession>","revision":4,"seed":42,"ticks":60,
    "initial":{"clock":[1,8,0,0],"fillProbability":0.05},"metricStreets":[0]}
   ```

   Copy `mapSession` and `revision` from the latest `map_snapshot`.
   For `metricStreets`, use a valid zero-based street index. `[0]` selects
   the first street. Watch playback. Use the returned
   `jobId` with `experiment_status`. Record intermediate `actualTicks`
   and confirm completion at 60 ticks and 120 simulated seconds.
   Check `experiment_result` for 60 measurements, units and final values.
4. Send `experiment_export` with that `jobId` and a unique `fileName`
   such as `opencode-42-01.json`. Open the returned path in the approved
   folder. Compare the job ID, sample count and final values with step 3.
5. Start a separate longer run. Call `experiment_cancel` while it runs.
   Check status again for `cancelled` and `complete: false`. Compare the
   partial sample count with `actualTicks`. If it finished first, retry
   with more ticks. A timeout alone does not confirm cancellation.
6. Disconnect the client. Change the background in FLUVI without saving.
   Reconnect, renew grants and check that a fresh snapshot shows the same
   map session and the new color. Quit FLUVI. A fresh capabilities call
   must fail. Reopen FLUVI from the desktop and retry with the saved URL.
   Confirm a new connection and check that grants must be renewed.
7. Separately, run the **same installed executable** with `--headless`
   and keep standard input open. Use its private printed URL in a temporary
   second client entry. Keep this URL out of shared files and test notes.
   Check that no window opens, `backend` is `headless`, rendering is
   unavailable and the snapshot shows a blank paused map. Close standard
   input, confirm the private endpoint stops and remove the temporary entry.

See [capture](desktop-mcp.md#presentation-and-capture),
[visible experiments](desktop-mcp.md#visible-experiments) and
[isolated maps](desktop-mcp.md#isolated-map) for details.
