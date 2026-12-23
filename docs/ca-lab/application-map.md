# FLUVI v2 application map

Read the rows for the affected features. Each link gives the behavior and
focused checks in [development.md](development.md), unless it names another
guide. Numbers are inclusive guide lines. If lines move, use the linked heading
up to the next heading. To locate a section, use `rg -n '^#' docs/ca-lab/development.md`.

Source paths in the tables start at `crates/ca-app/src/` (App),
`crates/ca-core/src/` (Core), `crates/ca-gpu/src/` (GPU) or
`crates/ca-analysis/src/` (Analysis). Look up the named symbol in large files.
Integration tests are in the same crate's `tests/<target>.rs`. App binary
tests for the render queue are in `render.rs`.

## Shared paths

- **Startup and frame:** `main.rs` → `app.rs` (`App::with_document`, `initialize`,
  `update`, `on_exit`). Start at `App::control_panel` for action dispatch.
  See [architecture](development.md#current-architecture) 3–19 and
  [shell startup](app-shell.md#startup-and-verification).
- **Edits and display:** `map_session.rs` owns the UI document. In `render.rs`,
  follow `Commands` and `Edit` to `Resources::prepare` for live state, then
  `PaintCallback` for drawing. In GPU `traffic.rs`, `TrafficScene` owns the
  simulation document and `TrafficDisplay` draws the buffers.
- **Tick:** App `timing.rs` → GPU `TrafficScene::tick` → Core `map_json.rs`
  (`MapDocument::tick`) → `traffic.rs` (`TrafficModel::tick_with_hook`).
  For movement see `traffic/evolution.rs`; for ordinary street rules see
  `traffic/rules.rs`. Regenerate `traffic_rules.rs` with
  `scripts/generate-traffic-rules.mjs`. Check Core `tests/traffic.rs`.

## Shell and map display

| Feature and guide | App | Core / GPU |
| --- | --- | --- |
| [Shell API and localization](app-shell.md#feature-api) | `shell/mod.rs`, `shell/ui.rs`, `shell/i18n.rs`, `shell/en.json`, `shell/es.json` | |
| [Preferences](app-shell.md#preferences), [fonts](app-shell.md#system-fonts), [icons](app-shell.md#ui-icons) | `shell/preferences.rs`, `shell/fonts.rs`, `icons.rs` | |
| [Help and guide](app-shell.md#full-information-and-guide) | `shell/help.rs`, `shell/help/` | |
| [Theme and sky](development.md#theme-and-map-background) 24–45; [theme files](app-shell.md#ui-themes) | `themes/mod.rs`, `shell/themes.rs`, `control_panel.rs` | Core `map_background.rs`, `map_json.rs` |
| [Road paint and resolution](development.md#road-appearance) 46–85 | `graphics.rs`, `control_panel.rs`, `render.rs` (`RoadControls`) | Core `geometry.rs` (`RoadPath`), `traffic.rs` (`lane_divider_dashed`); GPU `roads.rs`, `roads.wgsl` |
| [Pan, zoom, hover and cell edits](development.md#camera-and-cell-interaction) 86–116 | `map.rs` (`MapInteraction`), `map/ink.rs` | Core `camera.rs`, `cell_index.rs` |
| [Labels and minimap](development.md#map-labels-and-minimap) 985–1015 | `labels.rs`, `minimap.rs` (fit and input), `minimap/geometry.rs` (resolved paths), `minimap/roads.rs` (texture and rasterizer) | |
| [New, Open, Save and reset](development.md#map-files-and-session-replacement) 1016–1056 | `control_panel/constructor.rs`, `map_files.rs`, `app.rs` (`replace_map`), `map_session.rs` | Core `map_json.rs` (`MapDocument`) |
| [Campus, legacy vertices and zones](development.md#campus-and-legacy-vertex-curves) 1057–1089 | `vertices.rs`, `background.rs`, `render.rs` (`BackgroundCallback`) | Core `campus.json`, `map_json.rs` (`StreetPlacement::cells`); GPU `background.rs`, `background.wgsl` |

## Street and building editors

For tool activation start in App `control_panel/tools.rs`. For street commits
follow `app.rs` (`edit_streets`, `refresh_after_street_edit`) through
`map_session.rs` to Core `map_json.rs` (`MapDocument::edit_streets`).

| Feature and guide | App | Core unless marked GPU |
| --- | --- | --- |
| [Draw, select, delete](development.md#map-first-street-drawing-and-deletion) 239–268 | `map.rs`, `streets.rs` (sort order) | `streets.rs` (`StreetDraft`), `map_json.rs` (`delete_street`) |
| [Inspector, lanes and length](development.md#street-inspector-and-dimension-reconciliation) 269–302 | `inspector.rs` (fields and sliders), `inspector/lanes.rs` (diagram and hints) | `streets.rs`, `map_json.rs` (`reconcile_dimensions`) |
| [Bulk edit, creation form and edit sessions](development.md#bulk-streets-creation-form-and-edit-sessions) 303–329 | `bulk_editor.rs`, `street_dialog.rs`, `inspector.rs`, `handles.rs` | `streets.rs` (`StreetEdit`), `map_json.rs` |
| [Roundabouts](development.md#roundabout-streets) 330–351 | `map.rs`, `handles.rs`, `inspector.rs` | `streets.rs` (`RoundaboutDraft`), `map_json.rs`, `traffic/evolution.rs` |
| [Bézier curves](development.md#bézier-streets) 352–385 | `bezier.rs`, `inspector.rs`, `preview.rs` | `bezier.rs` (`BezierCurve`), `map_json.rs` |
| [Handle and body drags](development.md#direct-geometry-handles) 386–415 | `handles.rs`, `preview.rs`, `map.rs` | `streets.rs`, `geometry.rs`; GPU `roads.rs` |
| [Transfers and arrows](development.md#street-connections) 137–169 | `connections.rs` | `connections.rs`; GPU `traffic.rs` (`connection_arrows`) |
| [Connection drafts](development.md#map-first-connection-drafts) 170–210 | `connection_draft.rs`, `map.rs`, `app.rs` (`connection_form`) | `connections.rs`, `map_json.rs` (`add_connection`) |
| [Saved links](development.md#saved-connections-and-form-dialogs) 211–238 | `control_panel/constructor.rs`, `app.rs` (`prepare_connection_edit`) | `map_json.rs` (`replace_connection`, `delete_connection`) |
| [Building shapes](development.md#rectangular-and-polygonal-buildings) 416–440 | `buildings.rs`, `buildings/ui.rs` | `buildings.rs`; GPU `buildings.rs` |
| [Parking, cell picking and occupancy](development.md#functional-parking) 441–493 | `parking_form.rs`, `parking_form/ui.rs`, `map.rs`, `parking.rs` | `parking.rs`, `map_json/parking_document.rs` |
| [Building images](development.md#image-buildings) 494–525 | `building_images.rs`, `buildings/image_paint.rs` | `buildings/artwork.rs`, `buildings.rs` |
| [Reference image](development.md#reference-images) 821–841 | `reference_images/editor.rs`, `reference_images/gesture.rs`, `reference_images/codec.rs` | `map_json.rs` |

## Simulation and scenarios

| Feature and guide | App | Core unless marked GPU |
| --- | --- | --- |
| [Playback, fill, generation and lane changes](development.md#lane-changes-and-transport-controls) 117–136 | `toolbar.rs`, `transport.rs`, `timing.rs` | `traffic.rs`, `random.rs` |
| [Clock, demand profiles and simulation data](development.md#virtual-clock-and-hourly-profiles) 526–563 | `time.rs`, `simulation_data.rs`, `app.rs` (`time_dialogs`) | `virtual_time.rs`, `map_json.rs` (`reset_scenario_time`) |
| [Disruptions, rain and flood](development.md#disruptions-rain-and-instant-flood) 873–919 | `scenarios.rs`, `scenarios/rain.rs` (visuals), `app.rs` (`scenario_command`) | `disruptions.rs`; GPU `disruption_art.rs` |
| [Random accidents](development.md#random-accidents) 920–956 | `scenarios.rs`, `render.rs` | `accidents.rs`, `traffic.rs` |
| [Scenario library and JSON](development.md#scenario-library-and-json-exchange) 957–984 | `scenarios/shelf.rs`, `scenario_library.rs`, `app.rs` (`scenario_library`) | `scenario_json.rs` |

## Metrics, rendering and exports

| Feature and guide | App | Other crates |
| --- | --- | --- |
| [Live charts and road selection](development.md#traffic-metrics-and-road-selection) 564–607 | `metrics.rs` (`Delivery`), `metrics/panel.rs`, `metrics/chart.rs` | Core `metrics.rs`; GPU `traffic.rs` |
| [Vehicle art and main-map heat](development.md#density-heatmap) 608–627, 666–687 | `render.rs` | Core `traffic.rs`; GPU `traffic.rs` (`paint_styled`), `traffic.wgsl` |
| [Heatmap dialog and raster export](development.md#density-heatmap) 628–665 | `heatmap.rs`, `graphics.rs` | Core `heatmap.rs`; GPU `traffic.rs` (`heatmap_snapshot`) |
| [CSV, JSON and chart PNGs](development.md#metric-exports) 688–752 | `metric_exports.rs`, `metric_exports/dialog.rs`, `metric_exports/worker.rs`, `metric_exports/images.rs`, `job_progress.rs` | |
| [Complete Export ZIP](development.md#complete-export-zip) 753–776 | `metric_exports/complete.rs`, `render.rs` (`export_metrics`), `capture.rs`, `analyzer.rs` | |
| [File analysis and plots](development.md#native-metrics-analyzer) 777–820 | `analyzer.rs`, `analyzer/session.rs`, `analyzer/dialog.rs`, `analyzer/plots.rs` | Analysis `lib.rs`, `input.rs`, `statistics.rs`, `plot_data.rs` |
| [Map PNG and viewport](development.md#whole-map-png-and-viewport-capture) 842–872 | `capture.rs`, `render.rs` (`Commands::capture`) | GPU `capture.rs`, `capture.wgsl` |

## MCP and tooling

- [Desktop access and isolated maps](desktop-mcp.md): App `mcp_panel.rs`,
  `desktop_mcp.rs`, `desktop_mcp/protocol.rs`, `app.rs` (`mcp_request`).
  For [connections and demand](desktop-mcp.md#connections-and-traffic-demand)
  see `desktop_mcp/network.rs` and `desktop_mcp/snapshot.rs`.
  For [buildings and parking](desktop-mcp.md#buildings-and-parking) see
  `desktop_mcp/buildings.rs`, `Request::parking` and `App::handle_messages`.
  For [live simulation and weather](desktop-mcp.md#live-simulation-and-weather)
  see `desktop_mcp/live.rs`, `App::live_request`, `Resources::prepare`
  and `desktop_mcp/snapshot.rs`.
  For [seeded experiments](desktop-mcp.md#seeded-experiments) see
  `desktop_mcp.rs` (`run_headless`), `desktop_mcp/experiment.rs` and Core
   `map_json.rs` (`MapDocument::parse_seeded`), `metrics.rs`.
   For [batch comparisons](desktop-mcp.md#batch-comparisons) see
   `desktop_mcp/experiment/batch.rs` and `experiment.rs` (`Jobs::advance`).
   For [research exports](desktop-mcp.md#research-exports) see
   `desktop_mcp/exports.rs`, `experiment.rs` (`Finished`), `mcp_panel.rs`
    and `main.rs` (`--export-dir`).
    For [portable experiments](desktop-mcp.md#portable-experiments) see
    `desktop_mcp/experiment/bundle.rs`, `experiment/batch.rs` (`Batch::bundle`),
    `desktop_mcp/protocol.rs`, `desktop_mcp/exports.rs` and Core
    `scenario_json.rs` (`Scenario::has_unique_street_ids`).
   For [metric analysis](desktop-mcp.md#metric-analysis) see
   `desktop_mcp/metrics.rs`, `desktop_mcp/protocol.rs`, `desktop_mcp/experiment.rs`
   (`Finished`), GPU `TrafficScene::update_heatmap_street`, Core
   `heatmap.rs` (`Snapshot::refresh_traffic`) and the metric export and
   file analysis rows above.
   For [desktop activity](desktop-mcp.md#desktop-activity) see
   `desktop_mcp/experiment/desktop.rs` (`DesktopBatches`), `mcp_timeline.rs`,
   `App::live_request` and `render.rs` (`Resources::prepare_watch`).
    For [visible experiments](desktop-mcp.md#visible-experiments) see
   `App::live_request`, `Resources::prepare`, `Edit::intervention`,
   `desktop_mcp/experiment.rs` (`ExperimentRuns`) and GPU
   `TrafficScene::restart_traffic`.
  For [scenario exchange and persistence](desktop-mcp.md#scenarios)
  see `desktop_mcp/scenarios.rs`, `desktop_mcp/protocol.rs`,
  `App::scenario_library` and `ScenarioLibrary::change`.
  For [presentation and capture](desktop-mcp.md#presentation-and-capture)
  see `desktop_mcp/presentation.rs`, `render.rs` (`PresentationControls`,
  `Resources::prepare`) and `desktop_mcp/protocol.rs` (`Server::dispatch`).
  Use the [MCP checks](desktop-mcp.md#verification) and
  [manual client checks](mcp-clients.md).
- Desktop builds, packaging and releases: `scripts/desktop_build.py`,
  `scripts/package_native.py`, `scripts/desktop_release.py` and corresponding
  `scripts/test_*.py` files. Packaged MCP: `scripts/check_packaged_mcp.py`.
- Rendering measurements: [campus](campus-performance.md), [minimap](minimap-performance.md). CPU tick benchmarks
  and GPU trial: [street updates](street-update-performance.md).

## Verification

- Before building or testing, read **development.md 1090–1154**. Start at
  “During edits” for package checks and cache policy, then read
  [Verification stages](development.md#verification-stages) and
  [Background work and truthful status](development.md#background-work-and-truthful-status)
  for execution, reporting and delivery. Run the affected feature checks during edits.
- For [logs, profiling and GPU inspection](development.md#logs-profiler-and-gpu-inspection)
  read 1155–1173. For [tooling changes](development.md#tooling-changes) read
  1174–end. Cargo aliases: `.cargo/config.toml`; driver: `tools/ca-dev/`;
  stages: `scripts/verify.py`; CI entry: `scripts/cargo-ci.sh`.
