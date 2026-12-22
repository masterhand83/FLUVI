# Desktop and headless MCP

FLUVI v2 starts a local MCP Streamable HTTP server when you open the app.
No map file or account is necessary. Open **Map Constructor → MCP Connections**
and select **Copy URL**. In your harness, add a Streamable HTTP MCP server with
the copied URL: `http://127.0.0.1:43489/mcp`.

See [client setup and manual test results](mcp-clients.md) for OpenCode,
Claude Code, Codex and Google Antigravity.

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
Anyone with that URL on the machine can read, edit, replace and step this
process's map. Use `--headless --no-execution` to disable simulation control, stepping and experiments for all
clients of that process. `backend_capabilities` reports `executionGranted`.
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
| `network_edit` | Both | `mapSession`, optional `revision` or `targetRevision`, `change` (see below) |
| `simulation_step` | Both | `mapSession`, optional `revision`, `ticks` (1–8 desktop, 1–100 headless) |
| `simulation_control` | Both | `mapSession`, optional `revision` or `targetRevision`, `change` |
| `experiment_start` | Both | `mapSession`, `revision`, `seed`, `ticks`, `initial`, `metricStreets` |
| `experiment_batch_start` | Both | `mapSession`, `revision`, `metricStreets`, `initial`, `runs`, optional `limits` |
| `experiment_continue` | Desktop | `mapSession`, `revision`, `ticks`, `metricStreets` |
| `experiment_status`, `experiment_cancel` | Both | `jobId` |
| `experiment_result` | Both | `jobId`, `runIndex` for batches, optional `offset` |
| `experiment_export` | Both | `jobId`, `runIndex` for batches, `fileName` |
| `experiment_bundle` | Both | `jobId`, `fileName` |
| `scenario_export` | Both | `mapSession`, optional `revision`, `id`, `name`, `fileName` |
| `map_export` | Desktop | `fileName`, optional `view` (`wholeMap` or `viewport`) |
| `metrics_start` | Both | `source`, optional `fileName` |
| `metrics_status` | Both | `analysisId` |
| `scenario_capture`, `scenario_save`, `scenario_update` | Both | `mapSession`, optional `revision`, `id`, `name` |
| `scenario_import` | Both | `mapSession`, optional `revision`, `scenarioJson` |
| `scenario_list` | Both | `{}` |
| `scenario_load` | Both | `mapSession`, optional `revision`, `id` |
| `scenario_delete` | Both | `id` |
| `map_presentation` | Both | `mapSession`, optional `revision`, `change` |
| `map_capture` | Desktop | `{"view":"wholeMap"}` (default) or `{"view":"viewport"}` |

Pass the project JSON text (up to 16 MiB) in `mapJson`. FLUVI validates it
before replacement. A successful replacement returns `saved: false`.
Errors have `isError: true` and a structured `code` and `message`.
FLUVI has no MCP tool to read, save, overwrite, or delete project files.
Grants apply to FLUVI operations. They do not control other tools in the harness.
Both servers listen only on `127.0.0.1` and reject browser origins.

`map_snapshot` reports street geometry, vehicle positions, parking capacity
and occupancy, connections, hourly profiles, playback, rain, disruptions,
and the full available metric history in time order. Scope
indices to `mapSession` and `revision`. Discard them after replacement or
a geometry, network, simulation or presentation change, including manual camera movement.
`editRevision` also tracks simulation edits such as a
generation override. Normal ticks advance `tick` without changing these
revisions. Use all four fields to identify the captured state.

## Connections and traffic demand

On desktop, select **Allow changes to connections, lanes, traffic demand, buildings, parking and map presentation**
for the client. Check `networkEditGranted` in `backend_capabilities`. Read
and replacement permissions are separate. Use `project_import` in headless
mode or open a map in the desktop app to supply the streets.

Copy `mapSession` and `revision` from one `map_snapshot` into each request.
To allow intervening configuration edits, omit `revision`. In that case
copy `targetRevision` from the snapshot for changes with indices. This
protects targets after lane removal, street changes or connection reindexing.
Global settings and steps only require `mapSession` to identify the map.
Set `change` in `network_edit` to one of these objects:

```json
{"type":"addConnection","link":{"type":"linear","mapping":{"sourceStreet":0,"sourceLane":0,"sourceCell":-1,"destinationStreet":1,"destinationLane":0,"destinationCell":0}}}
```

Use `replaceConnection` with `index` and `link`, or `deleteConnection` with
`index`. The index is the position in `connections`. Streets, lanes, physical
cells and connections start at zero. Source cell `-1` follows the last
physical cell. All rows must join the same ordered pair of streets.
For `incorporation`, supply `rows` of `{mapping, enabled}`. For `probabilistic`
and `weightedSplit`, supply `rows` of `{mapping, probability}`. Independent
trials run in row order. A weighted split needs at least two rows with one
source and a probability total of 1.

| `change.type` | Other fields |
| --- | --- |
| `bulkLanes` | `streets`: unique indices; `directions`: 1–10 values (`forward` or `reverse`). The array length sets the lane count on each street. Reducing it removes out-of-range cells and endpoints. |
| `direction` | `street`, `lane`, `direction` |
| `laneGeneration` | `street`, `lane`, `enabled` |
| `streetKind` | `street`, `kind`: `generator`, `connection` or `sink` |
| `generation`, `laneChange` | `street`, `probability` (0–1) |
| `generationOverride` | `probability` (0–1), applied to generators before hourly scaling |
| `clearGenerationOverride` | No other fields. Use stored probabilities again. |
| `profiles` | `enabled`, `week`: seven arrays from Sunday through Saturday, each with 24 hourly multipliers (0–3) from midnight |

Headless returns `status: applied`. Desktop returns `status: accepted` for
changes that the app accepted for rendering. Read `map_snapshot` to check
the result before the next edit. On `state_changed`, read a new snapshot
and check the targets again. `busy` can indicate a full queue or an active
editor. Invalid edits leave the network unchanged. Desktop street and lane
edits pause traffic. Select Resume to run traffic again.

## Live simulation and weather

On desktop, select **Allow control of playback, time, traffic and weather**
for the client. Check `executionGranted`. Grant map access separately to
read observations. Use a fresh `map_snapshot` before each edit.

```json
{"mapSession":"<session>","revision":3,"change":{"type":"disrupt","street":0,"lane":1,"cell":3,"kind":"flood"}}
```

Use these `change` objects with `simulation_control`. For a physical cell,
include `revision` or `targetRevision` from the snapshot. All indices start
at zero, including those for reverse lanes.

| `type` | Fields and effect |
| --- | --- |
| `pause`, `resume` | Stop or start automatic ticks. Check `playing`. |
| `speed` | `rate`: 1–60 ticks per second. |
| `time` | `clock`: `[weekday,hour,minute,second]`, Sunday = 0, hour 0–23. Resets ticks, traffic, parking occupancy and metrics. Keeps disruptions and playback state. |
| `insert` | `street`, `lane`, `cell`: put one vehicle in an empty cell. |
| `clearVehicles`, `randomFill` | Clear vehicles or supply `probability` (0–1) to fill empty cells. Both keep blockers. |
| `disrupt` | `street`, `lane`, `cell`, `kind`: `laneBlock`, `flood`, `pothole`, `worker`, `tree` or `cone`. Requires an empty cell without a parking endpoint. |
| `removeDisruption`, `clearDisruptions` | Supply `street`, `lane`, `cell` to remove one blocker. Clear takes no fields. |
| `rain` | `active` and `probability` (0–1). Each tick can flood one eligible cell. Stopping rain keeps existing floods. |
| `instantFlood` | `percent`: integer 1–100. Adds up to that percentage of all cells, rounded to the nearest cell, limited by eligible empty cells. |
| `massFlood` | Replace disruptions with floods outside lane 0. Vehicles and parking endpoints stay. |
| `randomPotholes` | Replace disruptions with potholes using a 5% trial per eligible cell. |

Flood blocks physical traffic cells. Inspect `disruptions`, `rain`, and
`vehicles` in `map_snapshot`. A live command returns `status: applied`
after the simulation owner applies it. A stale revision returns `state_changed`.
While playing, traffic can move before the next observation.

For an exact tick count, pause first. Then call `simulation_step`:

```json
{"mapSession":"<session>","revision":4,"ticks":3}
```

Each tick uses the current hour for generation and advances an active clock
by two seconds after traffic moves. Check `tick`, `clock` and `vehicles` in
the next snapshot.

## Seeded experiments

Use `map_snapshot` to get the session and revision. For example, call
`experiment_start` with these arguments:

```json
{"mapSession":"<session>","revision":4,"seed":0,"ticks":600,
 "initial":{"clock":[1,8,0,0],"fillProbability":0.05},"metricStreets":[0,2]}
```

Supply an unsigned 64-bit seed, a positive tick count (two seconds per tick)
and distinct street indices. Select at least one street. All streets run.
FLUVI calculates one series for the selected streets together. The clock
uses `[weekday,hour,minute,second]`, Sunday = 0. The map's clock switch
controls calendar advancement. Elapsed time always advances.

FLUVI copies the unsaved configuration and current scenario, including
disruptions, rain settings and generation override. It clears live vehicles,
parking occupancy, temporary accidents and metric history. If street IDs
conflict, the copy uses `experiment-<index>` IDs for scenario matching.
FLUVI reserves memory for all requested samples before the first tick.
If this fails, the record shows `failed` and zero ticks. FLUVI initializes the
random streams from `seed` and fills empty cells with `fillProbability`
(0–1). Use 0 for an empty start. In headless mode, later edits and playback stay separate.

Keep the returned `jobId`. Call `experiment_status` with `{"jobId":"<id>"}`.
Check `actualTicks`, `requestedTicks`, `simulatedSeconds` and `status`.
While `running`, a new start or result request returns `busy`. To stop,
call `experiment_cancel` and check the returned status. A client timeout
does not confirm cancellation. A run can finish before cancellation arrives.

For `completed`, `cancelled` or `failed`, call `experiment_result`. Only
`completed` sets `complete` to true. Check `error` for a failure. Record
version 1 includes `fluviVersion`, the original `request`, `mapJson`,
`scenarioJson`, `rainActive`, `generationOverride`, final `vehicles` and
`units`. The initial clock in `request` overrides the saved clock in
`mapJson`. Each measurement covers one completed tick, starting at tick 1.
Speed is the percentage of vehicles with a free cell ahead. Each page
contains up to 1024 measurements. Pass `nextOffset` as `offset` with the
same ID until `nextOffset` is null. Partial runs retain completed samples.

The headless process owns one job. Clients with the private URL and job ID
can read or cancel it after reconnecting. Disconnection leaves it running.
Retrieve all pages before starting another job. The next accepted start
replaces the previous record. Closing standard input stops the process
between operations and discards the job and results. The simulation checks
for shutdown between ticks and never waits for a client to read progress.

## Research exports

On the desktop, grant map access and execution. Select **Allow exports to a
folder…** for the same client. Select an existing folder. To stop exports,
select **Revoke export access**. For headless use, start FLUVI with
`--headless --export-dir DIR`. This grants export access to all clients
of that process. Without a folder, `backend_capabilities.exportGranted`
is false. Scenario library access is separate.

After the run stops, call `experiment_export`:

```json
{"jobId":"<id>","fileName":"run-42.json"}
```

For a batch, add `runIndex`. Use an ASCII file name with letters, digits,
underscores, dashes and dots. Start with a character other than a dot.
Use the `.json` extension. Do not include a directory.

Pass the returned absolute `path` to the next tool. The JSON file has the
same fields as `experiment_result`, with all measurements and `nextOffset`
set to null. Check `complete` before using the data. Cancelled and failed
runs can have partial results.

FLUVI writes a temporary file in the approved folder and creates a hard
link to publish the completed file. Use a file system that supports hard
links. If you get `destination_changed`, check the original folder for
the file and approve the folder again. If you get
`destination_exists`, choose a new name. Native Save and Export dialogs
keep their usual replacement behavior.

## Portable experiments

Use the same permissions and file name rules as for research exports.
Each tool returns the absolute `path` of a new file.

- `scenario_export` takes the same inputs as `scenario_capture` plus
  `fileName`, for example `dry.json`. It writes scenario JSON and leaves
  the library unchanged. Pass the file text to `scenario_import`. Use
  distinct street IDs (or distinct names if IDs are absent). The export
  rejects ambiguous IDs and scenarios larger than the 16 MiB import limit.
- `map_export` saves a PNG. Use `{"view":"viewport","fileName":"detail.png"}`
  for the current view. Omit `view` for the whole map. Use `map_capture`
  when you need an inline image and a matching observation ID.
- After an experiment or batch stops, call `experiment_bundle` with
  `{"jobId":"<id>","fileName":"study.json"}`. Move this one file to share it.
  Check the map metadata and artwork for private information before sharing.

### Bundle schema and replay

`bundleVersion: 1` identifies a JSON object with these fields:

- `progress`: final `experiment_status`, including failure details and batch
  counts. Tick counts here refer to the last attempted run.
- `batchRequest`: the original ordered plan, including unstarted runs and
  limits, or null for one experiment.
- `records`: ordered `schemaVersion: 1` [run records](#seeded-experiments)
  with all available samples, initial observations, interventions and final
  vehicles. A setup failure before a record exists appears in `progress`.
- `missingDependencies`: locations in `mapJson` of missing or unreadable
  artwork. Uploaded images stay embedded. Built-in keys use the artwork in
  the same FLUVI installation version. Export never follows external paths
  or URLs.
- `reconstructionLimits`: reasons a seeded MCP restart cannot reproduce
  the run. Live observations omit prior history and random generator state.
  A restart does not apply recorded human or agent interventions.
- `complete`: true only for completed execution with no missing dependencies
  or known reconstruction limits. Check individual records for partial data.

To repeat a complete record, use the same FLUVI implementation and platform.
Check `fluviVersion`. In a fresh headless process:

1. Pass `mapJson` to `project_import`. Read `map_snapshot` for the new
   `mapSession` and `revision`. Refresh them after each change.
2. Pass `scenarioJson` to `scenario_import`. If `generationOverride` is
   non-null, use `network_edit` with `type: generationOverride` and that
   `probability`. If `rainActive` is true, use `simulation_control` with
   `type: rain`, `active: true` and the imported rain probability (0 to 1).
3. Replace `mapSession` and `revision` in `request` with the current values.
   Pass it to `experiment_start`. Compare `actualTicks`, `simulatedSeconds`
   and the measurements. For a batch, repeat these steps for each record.

## Metric analysis

Grant map access and execution. Call `metrics_start` with the contents of
a FLUVI CSV or JSON metric file. Do not send a local path. For example:

```json
{"source":{"format":"csv","content":"Marca de Tiempo,Densidad,Flujo,Generacion,Velocidad,Entropia\n08:00:02,25,1,0,50,1\n08:00:04,50,2,1,75,2\n"}}
```

The native analyzer accepts up to 16 MiB and 100,000 samples. Check
`samples` for the number of rows used. `skippedRows` lists rows that
had invalid numbers or a missing timestamp. Row numbers start at 1
for the first data record. An invalid time or incorrect CSV field
count stops analysis. Check `row` on the failed job.
To save the results of a file analysis, grant export access. Add
`"fileName":"report.json"` for the tables, units and sample count or
`"fileName":"plots.zip"` for the temporal, fundamental and distribution
plots. A metric file has no street geometry for a road heatmap.

Use `metrics_status` with the returned `analysisId` in the same session.
While `status` is `running`, check `stage`. On the desktop, Activity
shows the job until the worker finishes. On `failed`, read `code` and
`message`. On `completed`, read `results` and `units`. Table columns use
the native Spanish names. A new job replaces the previous result in that
session. Only one job per session and two per process can run at a time.

For a stopped experiment, use its job ID. For more than 100,000 samples,
supply `fileName`. FLUVI exports the full history and returns
`analysisWarning: "metrics_limit"` without numerical tables.
For a batch, add `runIndex`
inside `source`. To save all samples, grant export access and supply
a new `.csv` or `.json` name. For images, use `.zip`. The archive
contains five full-history chart PNGs, a summary and the all-street
density heatmap at the end of the run. Image text is in Spanish.
FLUVI draws these images on the CPU in either mode.
The [research export](#research-exports)
folder and file safety rules apply.

```json
{"source":{"jobId":"<id>","runIndex":0},"fileName":"first.csv"}
```

Check `runStatus`, `metricStreets` and `simulatedSeconds` before you
compare results. `requestedMetricStreets` identifies the initial selection.
`metricStreets` gives the final street IDs after any edits.
The duration includes only recorded ticks. Use
`experiment_result` for individual measurements. A successful file
operation returns an absolute `path`.

## Batch comparisons

On either endpoint, call `experiment_batch_start` with the same
permissions as `experiment_start`. Use compatible `scenarioJson` strings
from `scenario_capture`. For example:

```json
{"mapSession":"<session>","revision":4,"metricStreets":[0],
 "initial":{"clock":[1,8,0,0],"fillProbability":0.05},
 "runs":[{"scenarioJson":"<clear JSON>","seed":0,"ticks":600},
         {"scenarioJson":"<flood JSON>","seed":0,"ticks":600}]}
```

FLUVI runs each entry once in list order, including duplicates. Each run
starts from the same unsaved map, generation override and rain switch.
The supplied scenario sets the marks, rain probability and accident settings.
The seed, initial fill, clock and metric history restart for each run.
Optionally add `"limits":{"maxRuns":10,"maxTotalTicks":6000}`. Each
limit is independent and inclusive. FLUVI checks the full list before
starting. `limit_exceeded` leaves the previous job available. Omit
`limits` to use no research quota.

Pass `jobId` to `experiment_status` or `experiment_cancel`. Check
`batch.completedRuns`, `batch.totalRuns` and `batch.runIndex` (zero-based).
Tick counts and seconds refer to that run. A cancellation or failure stops
the batch. Earlier results remain available until the next accepted start.
If FLUVI cannot reserve storage for the batch, the start request returns
`resource_exhausted`. If it cannot reserve measurement or vehicle storage
for a run, that run reports `failed`, `errorCode: "resource_exhausted"`
and zero completed ticks. If a later run cannot start, check `setup_failed`
in `experiment_status`. Only runs that started have result records.

For `experiment_result`, add `runIndex` to `jobId` and keep both when
paging. You can read completed runs while later runs execute. Each record
has its own status. For completed runs, `speedDeltaPercentagePoints` is
the final speed minus the final speed of run 0. Use equal tick counts
to compare at the same elapsed time.

## Desktop activity

Open **MCP Connections → Activity**. Grant map access and execution to the
client. Use the desktop URL for `experiment_batch_start`. The desktop runs
one isolated batch on a worker thread. A visible experiment and a batch
have separate job IDs and result storage. A new accepted batch replaces
the previous batch results. Closing FLUVI discards the results.

Activity opens automatically on the first operation. Close the panel to
keep it hidden. Use **MCP Connections → Activity** to open it again.
It shows progress and recent tool outcomes. Select the current run
and **Watch**, or select a later run and **Watch later**. Only the selected
run sends traffic to the map view, at most once per 50 ms during normal
playback. Pan, zoom and the minimap use a separate camera.
**Return to workspace** ends the read-only view. Workspace playback can
continue during observation. Return to the workspace to use its playback
and edit controls. A short run can finish between display updates.

**Cancel batch** stops the worker after confirmation. **Cancel experiment**
stops a visible experiment. The client can also use `experiment_cancel`.
Disconnecting leaves the batch running. To retrieve results after reconnecting,
grant access again and use the saved job ID and run index.

## Visible experiments

Grant map access and execution. Read `map_snapshot` after the window opens.
Use the session and revision from that snapshot. If the view or configuration
changes before the request, read another snapshot and check the changes.

On the desktop, `experiment_start` replaces live traffic and clears chart
history. To keep the vehicles, parking occupancy, clock, random streams and
chart history, call `experiment_continue` instead:

```json
{"mapSession":"<session>","revision":4,"ticks":60,"metricStreets":[0]}
```

Both operations use the normal view and playback rate. You can edit the map
while it runs. Pause and resume remain available. Completion and cancellation
stop playback. When paused, `simulation_step` rejects requests that exceed
the remaining ticks. Replacing the workspace cancels the run and retains its partial
record. Read the record before starting the next experiment.

Use `experiment_status` to check `actualTicks` and `modified`. Result samples
count from the start of this job. The live chart keeps its own road selection.
The result includes `startTick`, `startClock`, `initialVehicles`, and the
original settings. `initialParking` lists building indices and occupied
spaces. `initialAccidents` gives the physical cells and remaining ticks.
Continuation uses live state and has no restart seed.
The record is not a checkpoint.

Each `interventions` entry gives the number of completed job ticks before the
change, its `origin` (`human` or `agent`), `kind` and `details`. Read entries
in order. Ordinary ticks and camera movements do not set `modified`. For
controlled comparisons use completed fresh runs with `modified: false`.

## Scenarios

The desktop and headless processes use the same user library. Their working
maps stay separate. Use **Allow map access** to list or capture scenarios.
To apply a scenario, enable simulation control. Loading a library entry also
requires map access.

1. Read `map_snapshot`. Copy `mapSession` and `revision` into `scenario_capture`
   with a string `id` and `name`, for example `"storm-1"` and `"Storm"`.
   The result identifies `mapSession`, `revision` and `tick`. Its
   `scenarioJson` field uses the native v1 format and records
   disruptions, rain probability (0–100 percent) and accident settings.
2. To try the setup, pass the JSON text (up to 16 MiB) to `scenario_import`
   with the current map session and revision. This leaves the library unchanged,
   even if the ID already exists. The native desktop Import button still saves
   a valid entry.
3. To reuse a saved setup, select an `id` from `scenario_list.entries` and
   call `scenario_load`. Both load and import check the street layout and cells,
   replace disruptions and stop rain. Check `disruptions` in a new snapshot.

Library writes are off by default. On desktop, select **Allow saving, updating
and deleting library scenarios** for the client. In headless mode, start
`ca-app --headless --allow-scenario-writes` to grant writes to all clients
of that process. Check `scenarioWriteGranted` in `backend_capabilities`.

`scenario_save` and `scenario_update` also require map access. Each captures
the live configuration at the time of the call. Save requires a new ID.
Update replaces an existing ID and sets its name. `scenario_delete` removes
the selected ID and leaves the working map unchanged.

## Buildings and parking

Use `network_edit` with the same grant, `mapSession` and `revision` as above.
Use the zero-based position in `map_snapshot.buildings` for `index`. Read a
new snapshot after each change. Deletion shifts later indices.

```json
{"type":"addBuilding","label":"Library","shape":{"type":"rectangle","center":[100,50],"size":[40,20]},"angle":15,"color":"#1F4E9E"}
```

Use `replaceBuilding` with `index` and the complete label and shape. Parking
stays in place. The optional saved angle defaults to zero degrees. Omit
`color` to keep the existing color. Use `deleteBuilding` with `index` to
remove a building, its parked vehicles and its endpoints.

Coordinates and sizes use saved world pixels (five per street cell). For a
polygon, use `{"type":"polygon","vertices":[[0,0],[40,0],[0,30]]}`. Supply
vertices in their final positions, including rotation. For artwork, use
`{"type":"image","center":[100,50],"size":[40,20],"image":"escom"}`.
Use a bundled key or a base64 data URL for a PNG, JPEG or WebP up to 5 MiB.
Snapshots return the assigned key or data URL. `missingImage` flags an
unknown imported key or absent upload data. `displayAngle` accounts for
the legacy rotation convention.

```json
{"type":"configureParking","index":0,"config":{"capacity":10,"pairs":[{"entrance":{"street":0,"lane":0,"cell":1},"exit":{"street":0,"lane":0,"cell":5}}],"entryProbabilities":[0,0,0,0,0,0,0,1,1,1,1,1,1,1,1,1,1,1,0,0,0,0,0,0],"exitProbabilities":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1,1,1,1,1,1]}}
```

Supply 1–10 pairs of distinct physical cells. Each list contains 24
probabilities from 0 to 1, starting at midnight. Capacity must be positive
and at least the live occupancy. Desktop checks occupancy before it replies.
Read `buildings[index].parking` for the working configuration. Find the
matching `building` in the top-level `parking` array for live `occupied`.
Use `disableParking` with `index` to release the cells and clear occupancy.
Invalid changes keep the previous configuration.

## Presentation and capture

Use `map_presentation` with the network edit grant. Copy `mapSession` from
`map_snapshot`. Include `revision` to reject a change if the configuration
has changed. Read a fresh snapshot after each edit.

```json
{"mapSession":"<session>","revision":0,"change":{"type":"background","color":"#123456"}}
```

Both backends accept these `change` objects:

- `background`: set `color` to `sky`, `blue`, `guinda`, `grey`, `white`
  or `#RRGGBB`. The virtual clock affects the displayed color.
- `reference`: supply `dataUrl` with embedded image data (16 MiB maximum),
  `x`, `y`, `width` and `height` in saved pixels. The origin is the top
  left. Optional fields are `rotation` in degrees (default 0), `opacity`
  from 0 to 1 (default 1), `visible` (default true) and `locked` (default
  false). This replaces the layer. `removeReference` clears it.

Desktop also accepts these changes:

```json
{"type":"camera","center":[5,2],"width":10}
{"type":"roads","surface":[48,48,74],"edges":[133,130,164],"dividers":[239,234,255],"resolution":"balanced"}
{"type":"vehicles","heat":true}
```

Camera coordinates and width use cell units. The app applies normal pan
and zoom limits. Road colors are RGB bytes. Resolution can be `performance`,
`balanced` or `quality`. Check `background`, `referenceImage` and `viewport`
in the snapshot for the actual settings. The viewport uses the same
coordinates as street geometry.

To get an image and its data while traffic runs:

1. Check `renderingAvailable` and `mapReadGranted` in `backend_capabilities`.
2. Call `map_capture`. Use `{"view":"viewport"}` for the current map panel
   at its physical pixel size, or `{}` to fit the whole map with padding.
   The result contains a PNG image block and structured dimensions and state
   identifiers. Capture does not move the camera.
3. Call `map_snapshot` with `{"observationId":"<ID from map_capture>"}`.
   The server retains the data for the last successful capture per client
   session. Another capture replaces it. An unknown or expired ID returns
   `observation_unavailable`. A request with `{}` always reads live data.

The desktop shares one capture slot with PNG save and Complete Export.
Retry `busy` after the active job finishes. Headless returns
`rendering_required` for capture and desktop view controls. Numerical
snapshots and stepping remain available without a display.

## Verification

- `cargo nextest run --locked -p ca-app --test mcp_desktop portable_` checks
  scenario files, moved bundle replay, missing artwork and failed runs.
  The desktop activity, visible experiment and PNG checks below also cover
  cancelled batches, intervention records, continuation limits and PNG files.

- `cargo nextest run --locked -p ca-app --test mcp_desktop metrics_`
  checks file analysis, native fixture values, full run exports, chart
  traces, heatmap cells and desktop requests during calculation and image
  export. It also checks Activity after a worker failure and a CSV export
  above the analysis limit.

- `cargo nextest run --locked -p ca-app --test desktop_activity` checks
  desktop batch progress, selected frames, both cancellation paths and results.
  In a native window, start a long second run after a short first run. Watch
  the second run, zoom, return, and check workspace playback. Disconnect,
  check that progress continues, and cancel from Activity. Reconnect and
  compare the second record with the final tick count.

- `cargo nextest run --locked -p ca-app --test mcp_desktop batch_` checks
  explicit combinations, known traffic outcomes, speed comparisons, optional
  limits and result retention after cancellation or resource failure.
- `cargo nextest run --locked -p ca-app --bin ca-app --test mcp_desktop visible_`
  checks seeded starts, live continuation, recorded edits and step limits.
  In a native window, start a 25-tick experiment. Click Clear Vehicles during
  playback and change rain through MCP. Check progress, both intervention
  origins and final tick 25. Continue for three ticks. Check that the live
  history has 28 samples and the continuation record has three.
- `cargo nextest run --locked -p ca-app --test mcp_desktop` checks the public MCP
  interface with the reusable client in `crates/ca-app/tests/support/mcp_client.rs`.
  The test reads geometry after edits through the same `MapSession` used by the
  desktop. It also starts the headless executable and checks both endpoints.
- `cargo nextest run --locked -p ca-app --bin ca-app mcp_png` checks decoded
  pixels, the camera and the saved observation after traffic advances.
- The desktop release workflow starts the packaged native executable on Linux
  x64, Windows x64, macOS x64, and macOS arm64. It runs both modes together,
  creates a headless project, and checks the desktop URL. It verifies that an
  unapproved client cannot read or replace the visible map. The window must
  continue after disconnection and the listener must close at exit.
- Check external harnesses manually. Record each harness version with the
  result. This release check does not establish harness compatibility.
