# FLUVI v2 development and verification

## Current architecture

The native app runs the CPU traffic model in `ca-core` and displays its lane
and vehicle buffers through `ca-gpu`. `ca-app` owns the UI, tick timing, logging,
and F12 profiler toggle. The smoke run checks completed frames, completed traffic
ticks, a non-zero vehicle count, and app errors with a real native window.

The optional GPU street-update trial showed no full-tick speedup on the
development laptop and was not merged. CPU remains the only simulation mode.
See [street-update-performance.md](street-update-performance.md) for the CPU,
windowed, and GPU comparison measurements and repeat commands.

Use `ca-core::metrics` for tick-based traffic estimates on the simulation side.
Keep `ca-analysis` for native metric-file analysis. Use bounded input/output
channels, non-blocking result delivery, and shutdown when input closes. Never
wait for a slow or closed result consumer during shutdown.

## Fast edit loop

The native [app shell](app-shell.md) owns localization and saved UI preferences.

### Theme and map background

Apply the saved theme before drawing the first widget of each frame. Charts
use the current UI visuals. The theme stays in the native preferences file,
not the map file.
Advanced settings → App settings selects portable JSON UI themes and UI/map fonts.
Oxanium is the bundled initial UI font; saved font choices remain unchanged.
Customization retains map-only appearance controls. Built-ins and custom files use
the same schema. See [app-shell.md](app-shell.md#ui-themes) for import, export,
the plugin directory, and color roles. Theme code stays in `ca-app::themes`;
native exchange jobs stay in `shell::themes`, outside simulation/render state.

`ca-core::map_background::MapBackground` owns the v1 sky palette and luminance
shading. The live map, customization preview, and GPU capture use this model
at their virtual clock time. Customization edits use the ordered edit queue;
the UI document changes only after the queue accepts the edit.
Map JSON stores the preference at `personalizacion.fondoMapa`. Missing or invalid
preferences use `sky`; New Map also uses `sky`.

Focused checks: `cargo test -p ca-core --test map_background` and
`cargo test -p ca-app --test theme --test control_panel --test metrics --test capture`.

### Road appearance

Customization has global road edge, surface, and lane-divider color controls.
Advanced settings → Graphics has a separate Road resolution control:
Performance (1 output pixel curve error), Balanced (default, 0.5 pixels), and
Quality (0.25 pixels). These settings are session-only. New/Open retain them;
restart restores the Fine surface `#30304A`, edges `#8582A4`, divider paint
`#EFEAFF`, and Balanced. The default solid stripe is `#FFCF9C`. A custom
divider color applies to both solid and dashed stripes. Map JSON and native
preference files do not store road appearance.

Fine uses road-aligned grain at 18 or more pixels per cell. The road mesh
includes contrasting chevrons inside the first and last cells of each lane,
one central marker for streets shorter than four cells, and two markers a
half turn apart on rings. Vehicles and later streets cover this paint.
The comparison page remains in `prototypes/road-styles/` (Fine is `?v=2`).
Set `FLUVI_ROAD_VIEWS` to an output folder for the `road_views` GPU test to
save `fine.rgba` (1161 × 416, RGBA8) for comparison with the mixed-lane view.

`ca-core::geometry::RoadPath` supplies display-only lane boundaries from existing
street geometry. It does not change cells, lane widths, or hit areas.
`Calle::lane_divider_dashed` reads the configured probability and adjacent travel
directions: opposing lanes are always solid, same-direction lanes are solid at
zero and dashed at every positive probability.

`ca-gpu::roads` retains continuous road ribbons, with antialiased boundaries and
arc-distance dashes. Camera scale buckets, geometry revisions, and road resolution
invalidate meshes; colors only update a uniform. Replaced GPU buffers are dropped.
Sampling and vertex storage are bounded by the existing device buffer limit.
Rejected cache keys retain the previous mesh without allocating or retrying on
unchanged frames. Geometry-handle and Bézier previews use a separate retained
road ribbon through the same shader; editor outlines remain a UI overlay.
The view/control channel publishes appearance while paused without a traffic tick.
Whole-map PNG and Complete Export snapshots freeze the same appearance;
captures use their own output pixel dimensions for road quality.

Focused checks: `cargo test -p ca-core --test road_path --test lane_dividers`,
`cargo test -p ca-gpu --test road_appearance --test traffic --test capture`, and
`cargo test -p ca-app --test graphics --test control_panel --test capture`.

### Camera and cell interaction

`ca-core::camera::Camera` owns the world/local-screen transform, cursor-anchored
zoom, resize, and pan limits. `WorldView` is the same origin/span sent to the GPU
shader. Screen points are relative to the map panel, not the native window.
Zoom is limited to 0.25–32 times the fitted scale. Pan limits retain a visible
strip of the map bounds; limits take priority over cursor anchoring.

`ca-core::cell_index::CellIndex` indexes lane-major physical cell centers.
Geometry owners call `sync` after geometry edits or map replacement. The full
coordinate signature rebuilds only changed streets, independent of traffic
values. `find_nearest` retains v1's strict one-cell radius and street/lane/index
tie order. `nearby_streets` returns topmost-first candidates. The current
`sync_oriented` supplies tangent axes for rotated cell footprint checks.
Use the same centers and axes for input and GPU display.

`ca-app::map::MapInteraction` handles mouse drag, wheel zoom, pixel-trackpad pan,
Ctrl-scroll/trackpad pinch zoom, single-touch drag, and two-finger pan/pinch.
The saved cell-detection setting controls the hover card, independently of clicks.
The card shows the street name and one-based lane and cell numbers. The
`MapFrame` tooltip field retains the zero-based `Name : index` format.
The reusable frame callback reads bounded channels: latest view/control state
and a separate ordered cell-edit queue. A full edit queue gives a warning rather
than silently discarding a click. Paused edits upload before that frame's paint;
running edits enter the CPU model and display on the next completed tick.
Pausing before that tick publishes the edit without advancing traffic.

Focused checks: `cargo test -p ca-core --test camera --test cell_index`,
`cargo test -p ca-app --test map_interaction`, and
`cargo test -p ca-gpu --test traffic`.

### Lane changes and transport controls

`ca-core::traffic::TrafficModel` runs lane changes after connection transfers and
before the street update. Changes use adjacent lanes with the same direction,
snapshot occupancy, destination reservations, waiting flags, and v1 crossing
cancellation. Scratch buffers are allocated when a street is created, not per tick.
`scripts/generate-lane-changes.mjs` evaluates v1 to produce the independent fixture.

`ca-app::transport::TransportControls` owns session-only fill and generation
settings. Clear and Random Fill share the ordered cell-edit queue. Paused edits
publish before painting; running edits publish at the next completed tick.
Both actions preserve special cells. Global generation replaces the generator's
stored probability before the hourly multiplier and respects disabled lanes.
It never edits the stored street configuration. The virtual clock supplies the
hourly multiplier before generation.

Focused checks: `cargo test -p ca-core --test transport`,
`cargo test -p ca-app --test transport_controls --bin ca-app`, and
`cargo test -p ca-gpu --test traffic`.

### Street connections

`ca-core::connections` owns physical-cell mappings, enabled incorporation rows,
independent probability trials, legacy weighted splits, and validation message keys.
`TrafficModel::add_connection` checks
all rows before registration, including disabled rows and equivalent `-1`/last
physical-cell duplicates. Reverse lanes reject sources at the last physical cell
and destinations at cell 0, except on single-cell streets, as in v1.

Transfers run after generation and before lane changes, in registration order.
Only values 1–6 transfer. Occupied destinations mark the source as waiting for
the street update; existing waiting sources do not transfer. Independent trials
test each mapping's own chance in row order. One destination is enough and no
total is required. A completed transfer empties the source, so later competing
rows cannot transfer that same car. If a successful trial finds an occupied target,
the source waits rather than trying another target.
Legacy `weightedSplit` links retain their saved weighted-choice behavior.

The test demo connects both lane directions across its three streets.
`TrafficScene::connection_arrows` exports world-space cell-center endpoints and
the source lane's travel direction on topology changes. Saved links, highlights
and draft previews use the same filled Kite head. At coincident centers only
the head appears, centered on the cell and facing along the source lane.
Otherwise the tip stays on the target and the tail extends for short links.
The head is 10 × 12 screen points, scaled down to a minimum of 55% when cells
are narrower than 14 points. `ca-app::connections::ConnectionOverlays` transforms endpoints with
the same view as the GPU map, clips them to the map panel, and draws after the
map callback. The toolbar checkbox hides all arrows without changing transfers.
Visibility is session-only and starts on. Its checkbox is in Tools → Map display.

Focused checks: `cargo test -p ca-core --test connections` and
`cargo test -p ca-app --test connection_overlays`.

### Map-first connection drafts

Use Tools → Connect streets, then click the source and destination streets.
The fixed panel at the map's top-left edits a separate draft. Select the type
before or after picking streets. Linear links are green, incorporation links
are orange, and probabilistic links are purple, in both previews and saved arrows.
Linear links fix their cells at the source lane exit and target lane entry;
both lanes are editable. Incorporation rows fix only the source exit; each row's
source lane, target lane, and target cell are editable. Probabilistic links share
one source with editable destinations and independent probabilities from 0 to 100%.
A new probabilistic draft starts with one destination at 100%. More destinations
can be added; probabilities are not normalized and do not need to total 100%.
The traffic model and map JSON retain fractions.
Lane numbers start
at 1; physical cell numbers start at 0. Source −1 means the last physical cell.
Defaults follow each lane's directional exit and entry, including roundabouts.

`ca-app::connection_draft::ConnectionDraft` owns draft rows and validation.
For new drafts, disabled merge rows are absent from preview, validation, and the
committed link. Editing a saved link retains its disabled rows for later reuse.
Invalid probabilities and duplicate mappings disable Save with a translated reason.
Cancel, Escape, bulk selection, another drawing tool, and map replacement discard
the draft without changing live connections. Draft picking takes priority over
cell edits, geometry handles, and camera pan.
The source marker follows hovered lanes before the first pick. After the source
pick, an unfinished arrow follows the pointer and snaps to eligible target cells.
Hover does not commit a pick. Lane and cell fields update the preview while input
still has focus, without waiting for Enter or focus loss.

Save validates through `TrafficModel::validate_connection`, then uses the ordered
render edit queue and `MapDocument::add_connection`. A full queue leaves the draft
open. Registration preserves live vehicles and tick state; the next tick uses
the new link. The map codec writes v1-compatible link fields plus an optional
`independentProbabilities: true` grouping marker for new independent trials.
Unmarked v1 probabilistic rows still load as independent trials. Existing
`weightedSplit: true` links keep their original semantics for compatibility.
Removing an independent destination never changes the remaining probabilities.

Focused checks: `cargo test -p ca-app --test connection_draft` and
`cargo test -p ca-app --bin ca-app saved_connection_uses_ordered_edits`.

### Saved connections and form dialogs

Map Constructor groups Open, Save, and New under the current map. Open starts
the native file picker. Reference Image is below the file controls. Saved
connections are in a collapsible subsection. Search matches either street name
without changing saved names. Each frame reads the current lane directions, so
incompatible links show a warning after a direction edit without a reload.
Show highlights a connection's arrows without changing the global arrow setting.
Edit opens the selected link in the draft tool. Save replaces it at the same
registration index; Cancel, Close, and Escape retain the original.
Create connections with Tools → Connect streets. The draft tools use
`ConnectionDraft::candidate` and the core validator. Saved endpoints and legacy
weighted-split semantics are retained during editing.
Saved incorporations can keep all rows disabled. Inactive saved rows do not
produce direction warnings or block replacement on direction alone; their
physical endpoints and duplicate constraints remain checked.

`MapDocument::replace_connection` and `delete_connection` keep traffic and JSON
in sync. When a legacy JSON entry contains several independent model links,
only the selected entry is split for editing; adjacent links remain in order.
Replacement validation excludes the original link, but still rejects duplicates
of other links. All commits use the ordered render edit queue. A full queue keeps
the draft open and leaves the document unchanged. Street topology edits cancel
open drafts so removed or reindexed links cannot be saved by an old index.

Focused checks: `cargo test -p ca-app --test saved_connections --test connection_draft
--test control_panel` and `cargo test -p ca-app --bin ca-app saved_connection_uses_ordered_edits`.

### Map-first street drawing and deletion

Use Tools → Street, then drag on empty map space. The preview shows the quantized
one-lane footprint and cell count. Escape cancels. A completed street is selected;
Delete (Supr) removes the selected street without confirmation. Text input and
vertex mode keep keyboard priority. When street drawing is off, map drags still pan.

`ca-core::streets::StreetDraft` supplies the shared preview/commit geometry.
`MapDocument::delete_street` removes owned links and remaps surviving indices.
`ca-app::map_session::MapSession::edit_streets` is the shared edit boundary and
publishes `StreetEvent::Drawn` / `Deleted` to registered feature callbacks.
The map input refreshes its oriented cell index and selector after each edit.
Selectors use Spanish primary-strength numeric collation, with physical index
as the tie breaker. Sorting never changes model order.

Topology edits use the ordered render edit queue. They rebuild display buffers,
not the simulation session: surviving traffic, tick count, and display shift stay
unchanged. New and Open still use the full replacement boundary below.

On the map, Ctrl+click selects a street without editing its cell. Ctrl+click on
empty space clears selection, even while a drawing tool is active. Normal clicks
edit cells and retain the current street selection. Selected geometry handles
still use normal drags; Ctrl+click
does not start a handle gesture. The street selector and automatic selection
after drawing remain available.

Focused checks: `cargo test -p ca-core --test street_editing`,
`cargo test -p ca-app --test map_interaction --test street_lists --test map_session`,
and `cargo test -p ca-gpu --test traffic`.

### Street inspector and dimension reconciliation

Select a street on the map or in Street Settings to open its floating inspector.
X/Y use the saved map's units (five units per cell). Length, lane count and typed
percentages commit on Enter, focus loss or Resume. Sliders apply immediately.
Percentages accept a dot or comma and show up to two decimals when idle. The
model retains fractions (0–1) when a control is inactive. To test extreme values,
run `cargo run -p ca-app --example street_inspector` and select Worst case or Curve.

`StreetEdit::Update` uses the same ordered queue as drawing and deletion.
`MapDocument::reconcile_dimensions` is the shared dimension boundary. It retains
physical cells and lane settings, adds forward/enabled lanes, and removes only
out-of-range link rows. A direction edit retains cell and vehicle positions and
publishes `StreetEvent::LaneDirectionsChanged`. Saved links that now oppose a
lane direction remain in the document.
Resizing can make a saved `-1` endpoint equivalent to an explicit endpoint, or
make a link point to its own cell. Keep these saved rows and their settings;
new connection registration remains strict, and self-transfers are inert.

Structural edits pause traffic and block manual steps. Resume ends focused
inspector edits and map gestures before traffic runs again. Closing the inspector
does not resume traffic. `inspector::geometry_error_message` gives map gestures
the same translated validation wording.

The control panel owns drawing and connection display in Tools, map file actions
in Map Constructor, and street selection/global generation in Street Settings.
The transport bar sits above the map, beside the control panel. Pause, Resume
and Step use icons with localized tooltips. Speed, Clear, Random Fill and Fill
density share the bar or move to a menu when the map pane is narrow.

Focused checks: `cargo test -p ca-core --test street_inspector`,
`cargo test -p ca-app --test street_inspector --test control_panel`, and
`cargo test -p ca-gpu --test traffic`.

### Bulk streets, creation form, and edit sessions

Shift + left drag selects streets only when every oriented cell corner is inside
the rectangle. This gesture cancels drawing, geometry previews, focused inspector
input, and single selection before other map handlers run. The floating bulk form
edits only lane count (1–10) and physical-lane directions. Escape or Close clears
the selection. `StreetEdit::Bulk` checks every candidate and the combined cell
budget before applying the batch through the dimension reconciler. A rejected
batch leaves all streets, traffic, and links unchanged.

Map Constructor → New Street opens the alternative creation form. It uses v1 map
coordinates, angle (0–360 degrees), and generation/lane-change percentages.
`StreetEdit::Create` and map drawing use the same street factory.

The inspector's Edit Position and Angle button starts a street-local edit session.
Its origin handle moves the street; its second handle rotates it without changing
cell count. Both show live geometry previews. Save retains accepted drags; Cancel,
Close, or Escape restores the original placement and physical cells. This is not
general undo. The ordered edit queue owns a separate snapshot in the render model,
so cancellation restores live traffic rather than the UI document's stale cells.
Other structural and transport controls are disabled during this session.
Starting a bulk gesture cancels the session.

Focused checks: `cargo test -p ca-core --test bulk_streets --test street_creation
--test street_sessions` and `cargo test -p ca-app --test bulk_editor
--test street_dialog --test street_inspector --test map_interaction`.

### Roundabout streets

Use Tools → Roundabout, then drag from the center to the inner radius. The live
preview shows the derived cell count. Invalid geometry shows a translated
reason. Escape cancels. Select a roundabout and drag its yellow inner-radius
handle to resize it; the inspector shows read-only radius and cell count.
Lane directions select clockwise (+1) or counterclockwise (-1) travel.

`RoundaboutDraft` owns validation and the v1 sector-count formula in cell units.
`StreetPlacement::cells` supplies circular cell centers and tangent axes for
both input and GPU display. `CalleConfig::periodic` selects a snapshot exclusion
update with wrapping in each lane. The dimension reconciler maps vehicles,
waiting cells, and link endpoints to the nearest sector angle when radius changes.
Roundabout links can use every physical cell, including the seam on reverse lanes.
The map codec validates and preserves center, radius, start angle, and geometry
type. Creation and resize use the existing ordered street edit queue and pause
boundary; Resume ends the active gesture.

Focused checks: `cargo test -p ca-core --test roundabouts`,
`cargo test -p ca-app --test map_interaction --test street_inspector`, and
`cargo test -p ca-gpu --test traffic`.

### Bézier streets

Select a straight street and use Convert to Bézier in its inspector. Select a
section's control or anchor to add a control or split that section. Splitting uses
exact De Casteljau subdivision. Select a point in the inspector or on the map;
drag its map handle to change its world position. The street cells and guide lines
update during the drag. The preview replaces the original street display, but it
does not change saved geometry, vehicles, or connections. Unchanged pointer
positions reuse the cached geometry and drawing mesh. Invalid candidates have a
red outline and a translated reason; if sampling is not possible, the live guides
and handle turn red instead. Release commits a valid edit; Escape or window focus
loss cancels the preview.
Curve strength scales the controls' perpendicular
deviation from each section's chord. Invalid edits keep the previous geometry.
Delete (Supr) removes a selected control or intermediate anchor, not the street.
The start and final endpoint cannot be removed.

`ca-core::bezier::BezierCurve` owns immutable sections and a shared sampled
geometry cache. Cell centers use arc distance and centered lane offsets, matching
v1. Display-only cubic rounding at non-collinear section seams does not change
saved anchors. The same oriented cells feed the GPU and the map hit index.
Validation rejects nonlocal lane overlap with a stable translated reason.

`StreetChange::Bezier` uses the existing ordered edit queue, pause boundary, and
dimension reconciler. Length follows arc length and is read-only in the inspector.
Origin and angle edits transform all curve points. The codec retains v1's
`bezierGeometry`, `bezierControls`, `endX/endY`, optional `bezierSegments`, and empty
`vertices`. `scripts/generate-bezier-fixtures.mjs` records independent v1 cell
coordinates for compatibility tests.

Focused checks: `cargo test -p ca-core --test bezier`,
`cargo test -p ca-app --test street_inspector --test map_interaction`, and
`cargo test -p ca-gpu --test traffic`.

### Direct geometry handles

Select a street with Ctrl+click or the street selector. Drag a yellow straight
endpoint to change its origin, angle, and cell count in one atomic edit. Drag a
roundabout's center to move it, or its radial handle to resize it. Bézier anchors
and controls retain their live curve preview. Every handle and body drag redraws
all affected lanes during input, with handles and curve guides on the live shape.
The preview replaces the original street display rather than adding a second
footprint. Drag the selected street's cells
to move its body; Bézier body picks use the oriented cell index, not its bounds.
A click without a drag still edits a cell.

`ca-app::handles::GeometryHandles` owns endpoint, roundabout, and body gestures. Handles use
the shared camera and fixed screen-space pick radii. All commits use the ordered
street-edit queue and pause boundary. `StreetChange::StraightGeometry` validates
the complete endpoint candidate before changing any saved fields, and uses the
dimension reconciler for vehicles and connections. Invalid drags retain the old
geometry and keep the inspector's translated error visible until the next gesture
or Escape. `ca-app::preview::GeometryPreview` supplies the shared display-only
geometry and cached mesh for direct handles and Bézier point edits. Unchanged
pointer positions reuse the preview; a camera or panel change refreshes its
screen coordinates. Body translation checks point bounds without resampling curves.
Only the active body drag caches source cell geometry.
Escape, focus loss, and Resume
end gestures. Active drawing tools block camera pan, including over existing
streets.

Focused checks: `cargo test -p ca-app --test map_interaction` and
`cargo test -p ca-core --test street_inspector`.

### Rectangular and polygonal buildings

Use Tools → Rectangle building for a corner-to-corner drag. Use Shift or
Square Lock to draw a square. Use Custom building to place vertices;
click the first vertex, press Enter, or select Finish to close the polygon.
Use Escape or Cancel to discard a draft.

Select a building to edit its stored name, coordinates, rotation, and fixed
six-color palette in the inspector. Drag the center to move, yellow handles to
resize or edit vertices, and the green handle to rotate. Use Map Constructor →
New Building to create either shape with numeric fields. Confirm Delete to
remove a building; Cancel retains all saved fields.

Keep geometry in v1 pixel coordinates in `ca-core::buildings`; convert by five
pixels per map unit at the display boundary. Reuse the v1 polygon validation
order, boundary-inclusive hit test, and error reasons. Apply a validated preview
only at gesture completion. `MapDocument::delete_building` also releases parking
endpoints and clears that building's occupancy.

Keep unknown JSON fields and custom colors when editing imported buildings.
Use the GPU zone path to retain building triangles until geometry changes.
Draw building fills below roads and their controls above roads.

Focused checks: `cargo test -p ca-core -p ca-app -p ca-gpu --test buildings`.

### Functional parking

`ca-core::parking` owns paired physical endpoints, capacity, hourly probabilities,
and live occupancy. `MapDocument::configure_parking` validates the complete
candidate before replacing owned endpoints. Disable and building deletion release
endpoints and occupancy. Street deletion remaps surviving streets; dimension
reconciliation removes complete pairs with an out-of-range endpoint.

Parking resolves inside the street-update phase, before CA rules. Retained
endpoint tables keep lookups independent of the number of buildings. Consumed
sources and spawned destinations use preallocated per-cell buffers. All decisions
read the same street snapshot, including downstream occupancy and waiting flags.
The virtual hour selects the entry/exit probabilities; missing curves default to
0.3 entry and 0.2 exit. Scenario-time reset clears occupancy without changing
configuration. Save/load retains configuration, not live parked vehicles.

`ca-app::parking::ParkingOverlays` retains world-space outlines and directed links
until `MapSession::revision` changes, including street vertex edits. Names and
artwork alone do not produce a functional outline. A bounded non-blocking channel
publishes render-owned occupancy to cached `(occupied/capacity)` labels.
`ca-app::parking_form::ParkingDraft` owns capacity, 1-based lane/cell text rows,
and 24-hour entrance/exit percentages. The building inspector and its Parking
Configuration dialog use the same fields, candidate conversion, and core
validator. Normal, Office, and Shopping Centre presets retain all v1 values.
Apply saves the complete valid draft; Cancel, Close, and Escape discard it.
Topology or selection changes discard stale draft addresses. Disabled parking
releases endpoints and occupancy when applied.

Each entrance/exit row has a Pick on Map button. Hover highlights the exact
physical cell and shows its street and 1-based lane/cell numbers. A click fills
only that draft endpoint; it cannot toggle traffic, move a building, or edit a
street. Escape or Cancel Cell Pick ends picking without discarding the draft.
Shift-click also selects a parking endpoint; it does not start bulk selection.
`MapInteraction::set_cell_picking` uses separate Parking and Connection modes,
so existing street-connection bulk-selection behavior remains unchanged.
Apply remains disabled until the active pick ends. The inspector and dialog
share this interaction. Selection, topology changes, and map replacement cancel
stale picks.

Entrance links and fields use blue with circle street markers. Exits use orange
with square markers. These color-blind-safe colors have dark map halos; labels,
marker shapes, and arrow direction do not depend on color alone. Arrowheads are
five screen pixels long (smaller for short links), independent of zoom.

Parking edits use the ordered render queue. The render-owned model checks live
occupancy before acknowledging a capacity change; only an accepted change updates
the UI document and retained overlays. A full queue or rejected change keeps the
draft. While a change is in flight, other edits wait without a blocking read.

Focused checks: `cargo test -p ca-core -p ca-app --test parking` and
`cargo test -p ca-app --test parking_form --test parking_picking`; render-queue checks:
`cargo test -p ca-app --bin ca-app parking`.

### Image buildings

Use Tools → Place building image, select a PNG, JPEG, or WebP file of at most
5 MiB, then click the map to place it. The initial maximum dimension is 120
saved v1 world pixels. Image corner handles and inspector dimensions keep the
aspect ratio. The image inspector hides the color palette and has Replace Image.
Replacement validates first, resets the size to the new aspect ratio, and keeps
the center, saved angle, name, and selection.

`ca-app::building_images` owns signature validation, bounded file reads, image
decoding, and native file dialogs. Workers return through bounded channels.
Cancel drops the receiver. Map replacement resets `BuildingEditor`, which drops
both upload and display jobs and releases its textures. Imported data URLs remain
unchanged in `Building` and map JSON. Decodes have a 64 MiB allocation limit.

The native executable embeds the v1 artwork with `include_bytes!`; no external
asset directory is needed at run time. `ca-core::buildings::artwork` maps v1 keys
to these assets. Renaming a bundled building writes its original key to `imagen`.
Bundled images and uploads marked `imageRotationConvention: 'legacy'` use the
negative v1 angle. New uploads use the positive angle. Geometry, picking, and
handles use the same convention as the textured quad.

Images and retained GPU shape triangles draw in saved building order after the
background zones and before traffic. Per-building GPU ranges let shape callbacks
interleave with image quads without rebuilding triangle buffers. Image zones have
no opaque fill or border, so transparent pixels show the map below.
The display cache releases images after replacement or deletion. Native file
dialogs can take focus without cancelling their pending image jobs.

Focused checks: `cargo test -p ca-core -p ca-app --test building_images` and
`cargo test -p ca-core -p ca-app -p ca-gpu --test buildings`.

### Virtual clock and hourly profiles

Tools → Simulation → Set date and time opens a weekday/time draft with a localized
preview. Apply uses the ordered render edit queue, clears vehicles and waiting
flags, resets generation and FPS, and installs the clock without a tick. It keeps
the map, blockers, generation settings, and pause state. Register UI feature
resets with `MapSession::register_scenario_reset`. Reset render-owned metrics in
`TrafficScene::reset_scenario_time`, and model state in
`MapDocument::reset_scenario_time`.

`ca-core::virtual_time` owns Sunday-based weekdays, the v1 default profiles, and
the fixed two seconds per completed tick. `MapDocument::tick` samples the current
hour before generation, then advances time after traffic. Manual steps use the
same path. Forecasts find the first change greater than 0.3 across the actual
weekly calendar; disabled profiles supply 1 and no forecast.

Tools → Simulation → Edit hourly traffic opens a separate 7 × 24 draft. Dot-decimal values
must be in 0–3. Presets, copy-to-all, and selected/weekday/weekend/all default
restoration do not change live profiles until Apply. Escape or Close discards
the draft. A full command queue retains the draft with a warning.
Starting a street edit session closes time/profile drafts, so Cancel cannot
restore old vehicles after a scenario reset. The Simulation data button in the
upper-right map corner opens the read-only inspector without resizing the map.
It shows the clock, vehicle count, traffic demand relative to its baseline, and
the next scheduled demand change. Technical details shows the step count, frame
rate, and graphics adapter. Clock and demand labels are cached until the clock,
profiles, or language changes.

The map codec reads and writes v1's `configuracionTiempo`, including zeros and
`usarPerfiles`. It also reads the older `multiplicadoresPorHora` array. Maps without
a switch retain the current switch. New/Open restore the clock after the feature
reset. UI day names come from the catalogs; `Clock::export_timestamp`
always returns the Spanish day and numeric 24-hour time.

Focused checks: `cargo test -p ca-core --test virtual_time --test map_json`,
`cargo test -p ca-app --test time_dialogs --test map_session`, and
`cargo test -p ca-app --bin ca-app scenario_time_command`.

### Traffic metrics and road selection

Open Simulation Metrics for five live value cards and charts. Select a card to
enlarge its chart above the other four. The pause control shares the main
simulation transport state. The information button shows measurement definitions
and the latest traffic observation. Select the road count for the alphabetical
checklist; Apply commits the draft, and Cancel retains the current selection.
Use Tools → Choose roads on map to toggle streets without editing vehicles or
geometry. Check solid green lines
for included streets and broken red lines for excluded streets; Escape ends
map selection.

Use `ca-core::metrics::Metrics` through `TrafficScene::tick`, once after each
completed traffic and clock update. Keep the rate interval separate from the
editable calendar: two metric seconds per tick. Reset the rate baseline when
the included street identities change. Count only values 1–6 as vehicles, and
include all physical cells in density. Retain v1's wrapped directional neighbour
check for estimated speed and its fixed throughput scale of 10.

Sample Shannon neighbourhood entropy every 60 ticks and reuse the value between
samples. Preserve v1's binary nonzero occupancy rule for entropy, including
obstructions; this rule does not add obstructions to vehicle counts. Publish
density, speed, throughput, and rate at two decimal places, and entropy at three.
Keep the complete numeric history in the simulation for exports.

Use `ca-app::metrics::Delivery` to send points through the bounded chart channel
without waiting. Retry unsent points from complete history on later frames.
Render only the latest 50 points in `MetricsPanel`. Use `metrics/chart.rs` for
distinct metric colours, labelled value axes, and immediate hover readouts with
sample markers. Use one shared time caption below the five charts. Fit each
value axis to its visible minimum and maximum and include a labelled zero baseline. Start
positive-only graphs at zero; extend below zero for negative samples. Add 10%
padding beyond nonzero extremes. Keep a nonzero range for
flat or empty histories, and show enough axis decimals to distinguish small
values from zero. Keep tooltips limited to the metric
name, localized timestamp, value, and short status. Reset histories on scenario
time and map replacement, with an ordered reset packet before new chart points.
Keep street selections on scenario-time reset; select all streets on a new map.

Run `node scripts/generate-metrics-fixtures.mjs` to regenerate the independent
v1 oracle. Focused checks: `cargo test -p ca-core -p ca-app -p ca-gpu --test metrics`,
`cargo test -p ca-app --test map_interaction --test control_panel`, and
`cargo test -p ca-app --bin ca-app scenario_time_command`.

### Density heatmap

Normal traffic uses the Pixel prototype's car and motorcycle on a 20 × 20 grid,
tinted with one of six colours. Each creation (generator, fill, click, or parking exit)
chooses one of twelve shape/tint pairs using a street-local visual random stream.
Traffic randomness and vehicle classes are unchanged. Loaded vehicles receive
appearances when the street is built; appearances are live state, not map JSON.
One byte per physical cell and a preallocated next-state byte buffer retain
appearance through movement, lane changes, connections, and dimension changes.
Non-vehicle cells can hold stale appearance bytes; always check the traffic value.
GPU packing uses bits 16–23 of the existing 32-bit cell; bits 0–7 remain the
traffic value and bits 8–15 remain the disruption mark. Draw calls, tile instances,
and upload size are unchanged. Box tests in the shader draw the silhouettes with
no image assets, texture samples, or per-frame random choices. Lane direction
and cell tangent rotate the art. Heat mode retains its square display.
The GPU test checks both directions against a material mask rasterized from
`prototypes/vehicle-styles/pixel.js` in Chromium.
Focused checks: `cargo test -p ca-core --test vehicle_appearance` and
`cargo test -p ca-gpu --test vehicle_heat --test traffic`.

Use Metrics → Density Heatmap for a live view of every street, independent of
the metric road selection. Vehicle colors show the vehicle count divided by
physical cells in a centered five-cell window in the same lane. Ordinary ends
clip the window. Roundabouts wrap without counting any physical cell twice.
Empty cells are grey and obstacles are near black; both count only in the
denominator.

`ca-core::heatmap` owns density and physical-cell snapshots.
`TrafficScene::heatmap_snapshot` uses retained display geometry and live CPU
traffic, without GPU readback. The dialog requests snapshots through bounded,
non-blocking channels at most five times per second, only while open.
Two shared snapshot buffers are allocated at startup or topology reset. The
renderer updates only an exclusively owned buffer and skips a sample if both
are still in use. Snapshot delivery does not allocate in the render callback.
Map replacement closes the dialog and releases its texture.

`ca-app::heatmap::render_offscreen` returns an aspect-fitted `egui::ColorImage`
within both requested size limits, capped at 4096 pixels per axis. A zero limit
returns an empty image. `HeatmapDialog::render_offscreen` uses the same renderer
without changing the dialog, its snapshot, or its texture.

The dialog and exported heatmap use green/yellow/red colors with a dark cell
outline and display
lanes at 1.6 times their physical width. The density samples, physical cells,
and main-map GPU display do not change. Neutral cells draw first, occupied heat
cells draw next, and obstacles draw last so overlapping display margins cannot
hide heat behind empty lanes. Balance and higher presets blend edge
coverage and use linear texture filtering. The dialog uses a larger backing
image as quality increases. `render_on_white_with_quality` allows a worker-only
8192-pixel axis limit for export supersampling; the dialog limit stays 4096.

On the recorded Ryzen 7 5700U laptop (2026-11-26), five CPU raster draws of the
8425-tile campus snapshot took 4.8–7.1 ms at Balance and 11.4–16.7 ms at
Ultraquality. This measures `render_offscreen_with_quality` only; it excludes
texture upload and the rest of the UI frame.

Focused checks: `cargo test -p ca-core -p ca-app --test heatmap`.

Use Metrics → Vehicle Heat on Main Map for the optional square vehicle display.
It starts off, is session-only, and stays unchanged across map and scenario-time
resets. It uses the same local density rules on all streets. It changes neither
vehicle classes nor obstacle textures, road arrows, simulation state, or metrics.

`TrafficDisplay::paint_styled` selects one of two pipelines compiled at startup
or topology reset. The normal pipeline compiles out heat calculations. The heat
vertex shader reads up to five physical cells per vertex invocation only for
vehicle tiles, then sends a flat color to the fragment shader. A tile uses six
vertices, so its window can be evaluated six times. Density is not calculated
per pixel.
Static lane bounds use 16 bytes per lane; existing 32-byte tile instances retain
their size, with the lane ID in the final word. Road arrows are part of the
retained street mesh. Both modes share traffic
uploads, geometry, and draw ranges. The coalesced view/control channel changes display mode
without allocating resources or repacking traffic.

GPU image checks: `cargo test -p ca-gpu --test vehicle_heat`.
For the manual timestamp benchmark, run
`cargo test -p ca-gpu --test vehicle_heat benchmark_vehicle_styles -- --ignored --nocapture`.
See [campus-performance.md](campus-performance.md) for results and measurement limits.

### Metric exports

Simulation Metrics → Tools → Export metrics has CSV, JSON (latest 50), and
seven-PNG ZIP download buttons.
Before a PNG export starts, the image-language modal asks for Spanish or English.
Confirm starts the snapshot request; Cancel, Escape, and backdrop clicks discard
the draft. Map and scenario-time resets close unconfirmed drafts. The language
choice changes report text and image timestamps, not the seven legacy file names
or the Spanish CSV/JSON format.
Only one metric export runs at a time. A bounded request takes one coherent
render-owned document and complete metric history after ordered edits and ticks.
A small progress bar advances at completed work stages and images, not elapsed
time or an ETA. It stays below 100% until the file write succeeds. The stage text
also identifies snapshot waits and native file selection.
This explicit user request may clone the history and map in the render callback.
CPU image drawing, heatmap calculation, encoding, native dialogs, and file writes
run on a worker. Map replacement drops requests still in the render queue.
An export that already received its snapshot can finish with the original map,
as with whole-map PNG capture. The single-job limit stays in effect until that
export finishes. Cancel and failed saves do not change traffic, the camera,
the heatmap dialog, or live charts.

`ca-app::metric_exports::{build_csv, build_json}` take an explicit history and
export context and return content, file name, and count for Complete Export.
CSV gets the complete history; `standalone_json` chooses the latest 50 points.
`build_json` does not apply a window. Context supplies the live virtual time,
profile settings, and an explicit UTC export date with millisecond precision.
Spanish headers, keys, timestamps, metadata, and statistics match v1 in either
UI language. JSON object insertion order is preserved for byte compatibility.
Run `node scripts/generate-metric-export-fixtures.mjs` to regenerate independent
fixtures by evaluating the unchanged v1 builders in both UI languages.
The current fixtures require no float-format exception. Values outside normal
metric ranges can use Rust/serde decimal or exponent spelling rather than JS
Number spelling; such differences are formatting only.

Offscreen drawing choice: SVG chart paths rasterized on the CPU with the existing
`resvg` dependency and system fonts. It needs no window, display server, GPU,
or mutable live chart. Plots use complete history and the live chart's numeric
axis rules and colors, but not its drawing state. Live traces are one UI pixel
wide and add time labels as space permits. Export traces are 1.5 pixels wide
at the 1600-pixel reference size, with up to six labeled time ticks. Every image
is opaque and has a white background. A fresh all-street heatmap uses the export document, not the
dialog's cached snapshot. PNGs are added one at a time to a stored ZIP (PNGs
already contain compressed pixels), with exactly these v1 names:

`densidad.png`, `flujo_vehicular.png`, `velocidad.png`, `tasa_de_cambio.png`,
`entropia.png`, `resumen.png`, and `mapa_de_calor.png`.

Use Advanced settings → Graphics → Export quality to select the saved preset:

| Preset | PNG width | Export sampling | Heatmap preview bounds |
| --- | --- | --- | --- |
| Performance | 1600 px | Native | 960 × 640 |
| Balance (default) | 1600 px | 2×, then downsample | 1440 × 960 |
| Quality | 2400 px | 2×, then downsample | 1920 × 1280 |
| Ultraquality | 3200 px | 2×, then downsample | 2400 × 1600 |

The setting controls metric PNGs and the separate heatmap view. It does not change
whole-map capture, CSV/JSON, simulation geometry, or main-map rendering.
`build_image_zip_with_options` accepts the selected language and quality for
Complete Export reuse; `build_image_zip` uses Spanish and Balance.

Focused checks: `cargo test -p ca-app --test metric_exports --test metrics
--test heatmap --test graphics --test metric_export_dialog --test control_panel`.

### Complete Export ZIP

Use Simulation Metrics → Tools → Export metrics → Complete Export (ZIP) to save
the complete metric history, five
charts under `graficas/`, summary, full map (`mapa_actual.png`), fresh heatmap, and native
analysis in one archive. It uses the current UI language and saved export quality.
File names and CSV/JSON data retain v1's Spanish format. In this archive, the
fundamental plot keeps v1's `diagrama_fundamental.png` name; the separate analyzer
dialog retains `diagramas_fundamentales.png`.

One bounded render request copies the document and complete history after ordered
edits, before the next tick batch. The map PNG fits the whole map with its saved
background and visible reference image, regardless of the camera position or zoom.
`metric_exports::CompleteExport::prepare` encodes all base artifacts on the export
worker before `finish` starts analysis. Later ticks, camera moves, and map replacement
cannot change those artifacts. No live chart or heatmap dialog state is used.
Analyzer failure adds `analisis_python_error.txt` instead of the analysis JSON and
three plots. A successful save then gives a translated warning, not a save error.
Cancelled or failed writes do not report a saved ZIP.
Whole-map capture and Complete Export share one capture-job limit.

Focused checks: `cargo test -p ca-app --test complete_export` and
`cargo test -p ca-app --bin ca-app complete_export_snapshot`.

### Native metrics analyzer

Use Simulation Metrics → Tools → Analyze a saved file to load a metrics CSV or
JSON export. The dialog
has numeric results and three plot tabs: temporal, fundamental, and distributions.
Save the current PNG or all three PNGs in a ZIP. File names, table columns,
weekday identifiers, and traffic-state identifiers keep their legacy Spanish
values. Only visible plot text and messages change with the UI language.

`ca-analysis::analyze` parses and normalizes the input and returns numeric tables
plus named histogram, box-plot, and hourly heatmap data. It uses Polars columns
and aggregates. Unprefixed times retain v1's Monday start
and midnight detection. Spanish weekday prefixes from current v1/v2 exports
identify the first weekday and subsequent weekday changes. Invalid numeric rows
are dropped, as in v1; bad timestamps and inconsistent JSON arrays give errors.
Input limits are 16 MiB and 100,000 samples.

`ca-app::analyzer::analyze_with_images` is the worker-only headless entry point.
It returns the numeric report and three opaque PNG images without a dialog,
window, GPU, simulation, or Python runtime. The example writes the complete
result for use by other tools:

```sh
cargo run -p ca-app --example analyze_metrics -- metrics.csv output-directory en
```

`analyzer::Session` owns a single analysis worker with a one-slot input queue.
Each request has a one-slot reply channel and a cancellation flag. New files,
Close, and Escape drop the old reply channel before any result is displayed.
The newest unsent request replaces the pending request. Workers skip cancelled
queued requests, never wait to deliver replies, and exit when input closes.
Changing language redraws plots on the worker without changing numeric tables.
Native open/save dialogs and file access also run off the UI thread.
The compact analyzer progress bar advances after numeric analysis and each of
the three plots. A new request owns separate progress state, so cancelled jobs
cannot update the visible bar. Close hides it. PNG/ZIP saves have their own
progress bar, including native file selection and the final write.

Regenerate the independent Python oracle with
`scripts/generate-analyzer-fixtures.py`; its module docstring gives the pinned
`uv` command. Numeric comparison uses a relative/absolute tolerance of `1e-9`.
Run `cargo test -p ca-analysis --test analyzer` and
`cargo test -p ca-app --test analyzer` for focused checks.

### Reference images

Map Constructor → Reference Image opens the local-file and HTTP/HTTPS URL controls.
Drag the image to move it, drag any yellow corner to resize it in proportion, or
drag the green handle to rotate it. The floating controls also set lock, visibility,
and opacity, and remove the image. Locked images do not capture gestures.
World geometry remains in v1 pixels; only display and input convert to cell units.
The textured quad draws after background zones and before buildings and traffic.

`ca-app::reference_images` owns bounded worker replies, the shared capture decoder,
textures, cancellable gesture previews, and the translated broken-link marker.
Linked reads have a 15-second timeout, at most three redirects, and a 16 MiB limit.
Local files are embedded as data URLs; links remain links. A failed link retains
all saved placement and display settings. Source replacement drops stale replies.
New/Open resets the editor, textures, and receivers through `MapSession`.
Reference edits use the ordered render queue so saves and captures see the edits.
The codec preserves the v1 `imagenReferencia` object and its unknown fields.

Focused checks: `cargo test -p ca-core -p ca-app --test reference_images` and
`cargo test -p ca-app -p ca-gpu --test capture`.

### Whole-map PNG and viewport capture

Use Tools → Save full map as PNG. Capture runs while traffic and camera input
continue. One request copies the render-owned document after ordered edits and
the current tick batch. A bounded channel transfers it to a worker. GPU setup,
image decoding, readback, PNG encoding, and the native save dialog run there.
The worker owns a separate `TrafficDisplay`; it does not change the live view
uniform. This user-triggered snapshot is the exception to hot-path allocation
and GPU-readback restrictions.

`ca-gpu::CapturePlan::whole_map` fits street-cell footprints, roundabout outer
edges, rotated/polygonal buildings, and the visible reference image. Background
zones draw but do not expand the crop. Padding is 12 saved v1 pixels per side;
output is at most 2400 pixels per axis and eight output pixels per saved pixel.
Captures use the same opaque background as the map panel. Image buildings draw
in saved order below roads. Reference images draw below buildings.
Reference decoding is separate from the 5 MiB building-upload rules. PNG, JPEG,
WebP, GIF, BMP, ICO, and SVG references are supported. Animated references use
their first frame. Linked reads have a 15-second timeout, at most three redirects,
and a 16 MiB input limit. Raster decoding has a 64 MiB allocation limit and an
8192-pixel axis limit. SVG output is capped at 2400 pixels per axis; SVG artwork
cannot read local files through image links. GPU polling is non-waiting, including
on the worker, so it does not hold a GPU fence lock while live frames submit.

Complete Export uses the same whole-map fit as the standalone PNG. If metric
history remains after the last street is removed, Complete Export can also render
a background-only map. Captures contain map content without editor handles,
dialogs, or other UI controls.

Focused checks: `cargo test -p ca-app -p ca-gpu --test capture`.

### Disruptions, rain, and instant flood

Scenario Settings shows six illustrated map brushes: lane block, flood,
pothole, worker, tree, and cone. Select a brush and press or drag over road cells
to paint. Select the same brush again or use Stop to exit paint mode. Painting
cancels the street-local edit session and other map tools. It does not move the
camera or replace vehicles or parking endpoints.
Click an existing obstacle, flood, or lane block to remove it, with or without
a paint mode active. The initial paint press can erase; later drag samples only
add disruptions. Removing a disruption clears its texture mark and leaves an
empty cell, without adding a vehicle. Clear Disruptions requires confirmation
and keeps vehicles.

`ca-core::disruptions` owns scenario actions and cell metadata. Metadata belongs
to each street's physical cells, so dimension reconciliation and deletion retain
only surviving marks (roundabouts use the existing angular remapping).
Flood all but one lane replaces disruptions and floods empty cells outside lane
0. Vehicles and parking endpoints stay. Scatter potholes replaces disruptions
with independent 5% trials on eligible cells.

Random rain starts off with a 10% probability. Each completed tick runs one trial
after street updates and before the clock advances. Selection is uniform over
eligible streets, then over that street's empty, non-parking cells. Rain uses
no per-tick allocation. Stopping rain keeps existing floods.

Apply to the whole map contains the one-shot actions. Flood now adds water to
empty cells. Its session-only percentage starts at 10% and ranges from 1 to 100%.
It uses partial Fisher-Yates selection and adds
`min(round(total_cells * percent / 100), eligible_empty_cells)` floods. Positive
half values round up, as in v1. The ticket's explicit count rule takes priority
over v1's minimum-one exception when the rounded target is zero.

Scenario edits use the ordered render queue and publish immediately, paused or
running, without an extra tick. The packed GPU cell keeps the traffic value in
the low byte and the texture ID in the next byte. The traffic shader and the
brush previews share one pixel-art palette and set of images. Flood covers the
full cell. Potholes retain a small tinted patch. Lane blocks, workers, fallen
trees, and cones leave the surrounding asphalt visible. Screen-space rain
particles run in real time during rain or flood painting unless Reduce Motion
is on. Probability sets density. Splashes follow the map. Slow frames reduce
splashes first, then drops. Map replacement resets scenario and flood controls.

Focused checks: `cargo test -p ca-core --test disruptions`,
`cargo test -p ca-app --test scenarios --test map_interaction --test control_panel`,
`cargo test -p ca-app --bin ca-app disruption_commands`, and
`cargo test -p ca-gpu --test traffic`.

### Random accidents

Scenario Settings → Random accidents starts off. Turning it on shows the
probability and duration fields. Its probability starts at 0.1% **per
road car per tick**, not per map. Duration starts at 60 simulation seconds and
accepts positive multiples of two seconds. Invalid input keeps the last valid
setting. All six road vehicle classes are eligible, including stopped cars,
new arrivals, and parking exits; parked occupancy is excluded.

`ca-core::accidents::AccidentSettings` validates the shared settings.
`TrafficModel` owns a separate seeded accident random stream and retained
per-cell lifetime storage. After street updates, existing blocks lose one
remaining tick and expired blocks disappear; new accident selection then turns
eligible cars into standard lane blocks without decrementing their new timers.
A two-second accident blocks the next movement step and expires before rain.
Rain can fill the newly empty cell on that step. Metrics no longer count the
car after conversion. No shader category or accident-specific metric is added.

Pause stops expiry; manual steps advance it. Turning the mode off stops new
accidents but keeps expiry running. Duration changes affect only new accidents.
Clear Vehicles keeps accident blocks. Manual removal, Clear Disruptions, bulk
disruption replacement, scenario loading, and map replacement cancel the affected
timers. Scenario-time reset removes accident blocks but keeps ordinary blockers.
Resizing retains lifetime ownership with the existing physical/angular mapping.
Toggles and scenario-time resets do not reseed accidents.

Scenario JSON adds `modoAccidental` with `activa`, percentage `probabilidad`,
and integer `duracionSegundos`. Capture excludes live accident blocks and timers,
while retaining ordinary disruptions. Older scenarios use the default accident
settings. Loading restores all three settings; map replacement restores defaults.
Accident settings are scenario configuration, not map-file configuration.
The controls use the existing ordered render edit queue without pausing traffic.

Focused checks: `cargo test -p ca-core --test accidents --test scenario_json`,
`cargo test -p ca-app --test scenarios --test scenario_library`, and
`cargo test -p ca-app --bin ca-app accident`.

### Scenario library and JSON exchange

Scenarios → Scenario Library saves the current render-owned marks and rain
probability, including rain-only setups. Load uses the ordered render queue and
sets the active-name banner only after acceptance. It replaces disruptions, keeps
unmarked vehicles and the clock, and always turns random rain off. Map Open also
restores probability with rain off; older files default to 10%.

`ca-core::scenario_json` validates v1 street identities, lengths, lane counts,
physical addresses, and texture types before changing cells. Scenario exports use
v1 keys and percentage units, without a language field or rain activation switch.
`ca-app::scenario_library` runs library and native import/export I/O on a bounded
worker. The library is `fluvi/scenarios.json` under the platform app data directory
(`$XDG_DATA_HOME` or `~/.local/share` on Linux). Writes replace the file atomically;
failed writes retain the previous library. Map replacement keeps the library but
clears the active name and paint mode.

Focused checks: `cargo test -p ca-core --test scenario_json`,
`cargo test -p ca-app --test scenario_library`, and
`cargo test -p ca-app --bin ca-app scenario_exchange_queue`.
For independent v1 compatibility:

```sh
node scripts/check-scenario-json-compat.mjs --record
cargo run -p ca-core --example scenario_round_trip > /tmp/opencode/scenario-v2.json
node scripts/check-scenario-json-compat.mjs /tmp/opencode/scenario-v2.json
```

### Map labels and minimap

Tools → Map labels selects Off, Streets, Buildings, or Both. Labels start off
with a 14-pixel font. Font size must be a positive integer; invalid input keeps
the last valid size and shows a translated error. These display settings remain
unchanged on New/Open and are not part of map JSON or saved UI preferences.

`ca-app::labels::Labels` retains world-space anchors until the map revision changes.
Straight labels use the middle of the full road width and length. Bézier labels
use half the sampled arc length, not half the curve parameter or cell count.
Roundabout labels use the angle opposite the start at the middle lane radius.
Street text follows an upright tangent. Building text uses the stored center.
Text layout uses output pixels, independent of camera zoom, with a 12% dark
rounded backdrop and a two-pixel dark halo.

`ca-app::minimap::Minimap` fits street paths into a [cached road texture](minimap-performance.md)
with a fixed aspect ratio. `minimap/geometry.rs` keeps compact road sources and
resolves paths at the current physical density with a maximum deviation of 0.5
display pixels. Straight lanes use endpoints or a dot unless coordinate rounding
requires more samples. Rings use projected radius and close the seam. Bézier
lanes simplify sampled cell paths, and legacy curves use a bounded cell fallback.
World bounds use full-resolution cell extrema plus the existing 0.75 padding and
stay independent of simplification. `Minimap::geometry_stats` reports retained
and temporary endpoints. Its foreground input layer blocks map tools. Drag the
viewport rectangle to pan with the original pointer offset, or press outside it
to center the camera at that overview point. Camera zoom stays fixed; normal pan
limits still apply. New/Open clears geometry, texture and gestures.

Focused checks: `cargo test -p ca-app --test map_labels --test minimap
--test control_panel` and `cargo test -p ca-core --test camera --test bezier`.

### Map files and session replacement

Use `ca-core::map_json::MapDocument` to validate map JSON before replacing
the current session. Read roads before links. Keep unowned JSON fields for
later ports; omit language preferences. Save map configuration without live
vehicles, as in v1. Display straight streets, legacy vertex curves, roundabouts,
and Bézier streets.

Keep each saved v1 probabilistic link as a `Connection::ProbabilityTrial`.
Test its probability independently at its original place in registration order.
New v2 drafts use `Connection::ProbabilityTrials` for independent per-row chances.
`Connection::Probabilistica` remains only for previously saved weighted splits;
do not group imported v1 links into that type.

Register each feature's reset in `ca-app::map_session::MapSession`.
Use the `Pause`, `Tools`, and `Features` phases in that order. Keep session
display settings outside feature resets. When adding load support, restore
buildings/parking after links, then scenarios, personalization, and the clock.
Route New and Open through `App::replace_map`; use the render command channel
to replace CPU/GPU state and discard old cell edits before the next paint.

Use `ca-app::map_files` for native dialogs and file access on a worker thread.
Keep one file job active at a time. Test Cancel and invalid files without
pausing or clearing the current session.

Run `cargo test -p ca-core --test map_json`,
`cargo test -p ca-app --test map_session`, and
`cargo test -p ca-app --bin ca-app replacing_a_session` for focused checks.
To repeat the v1 compatibility check:

```sh
node scripts/check-map-json-compat.mjs --record
cargo run -p ca-core --example map_round_trip
node scripts/check-map-json-compat.mjs
```

Keep both generated fixtures under `crates/ca-core/tests/fixtures/`.
For a desktop acceptance check, open and save a map with the native dialogs,
save with Ctrl+S/Cmd+S, and cancel New Map. Check that Cancel retains the map
and that an invalid file gives a translated error.

### Campus and legacy vertex curves

Use `node scripts/export-campus.mjs` to capture the built-in v1 campus through
`guardarSimulacion`. Commit `crates/ca-core/src/campus.json` and the independent
`tests/fixtures/campus-baseline.json` together. Do not copy the v1 construction
code. On startup, load this document in the UI and the render worker.

Use `StreetPlacement::cells` for cumulative cell centers and tangent axes.
Keep f64 integration until the final f32 conversion. Preserve v1's negative
angle convention and its centered lane offsets for legacy curves. Keep saved
vertices beyond a resized street's last cell: they still control interpolation.
Initialize missing legacy connection-street vertices at 0, every 10 cells,
and the last cell.

Press Z to pause and enter vertex mode. Ctrl+click a street, then drag a yellow
handle. Press Z again to leave the mode. Check the translated badge while
the mode is active. Ignore Z in text fields. Route each edit through the
ordered edit channel; keep vehicles and links when rebuilding display geometry.
Keep the display shift fixed during edits so other map objects do not move.
Call `sync_oriented` after each accepted edit to refresh the cell index.

Read rectangular or polygonal zones from `backgroundAreas`. Keep their color
and label fields in map JSON. Allocate their GPU triangle buffer on map
installation. Draw it in `BackgroundCallback`, then draw labels before the
traffic callback. Use ear clipping for concave polygons. On New Map, replace
the zone layer with an empty layer. Do not add a zone drawing tool.

Run `cargo test -p ca-core --test campus`,
`cargo test -p ca-app --test map_interaction`, and
`cargo test -p ca-gpu --test traffic` for focused checks. Run the app's
`zones_stay_below` test for native layer order at three display scales.
See [campus-performance.md](campus-performance.md) for the laptop measurement.

During edits, use `cargo check --locked -p <package>`. Add `--tests` if test
code changed. When behavior changes, run the affected test target, for example
`cargo nextest run --locked -p ca-core --test camera`. Use `cargo dev edit` for a
workspace-wide check or `bacon check` for continuous compiler feedback. Plain
`bacon` defaults to Clippy.

Preserve `target/`. Use `cargo clean` only to diagnose a specific artifact problem
or when the user explicitly requests it. Profile/dependency changes can invalidate
cached results without deleting any files. Keep release/profiling settings stable
during normal edits. Read current settings from `Cargo.toml` and job count from
`.cargo/config.toml`, not from a duplicated version/profile list.

## Verification stages

| Command | Scope |
| --- | --- |
| `cargo dev edit` | Compiler check, all workspace targets |
| `cargo ci` | Format, tooling regression tests, strict Clippy, nextest |
| `cargo dev delivery` | CI stages plus the real-window smoke test |
| `cargo dev release` | Release build only; explicitly requested |
| `cargo dev status` | Latest run, stage states, commands, elapsed time and log paths |

Single stages are `check`, `fmt`, `tooling`, `lint`, `test`, `smoke`, and `release`.
For example, `cargo dev lint` records only the Clippy stage.
The command definitions and stage ordering live in `scripts/verify.py`.
The driver under `tools/ca-dev` has no dependencies on the app or its libraries.
It can run the formatter without first compiling wgpu.

Automation can call `sh scripts/cargo-ci.sh` directly, without even building the
small Cargo driver. Python 3 is required for verification tooling, not for the
native traffic app. Install missing Rust tools with:

```sh
cargo install --locked cargo-nextest
cargo install --locked bacon
```

## Background work and truthful status

For agent-driven verification, launch each expensive stage as a separate
background job. Send its result when the completion notification arrives before
starting the next stage. Do not hide check, tests, smoke and release behind one
long shell chain. Use combined workflows when a person or automation wants them.

Every run saves commands, exit codes, stage states and elapsed times under the
ignored `.verification/` directory. Compiler output goes into one log per stage;
the console prints stage boundaries and the last 30 log lines on failure.
`cargo dev status` locates the latest-started run through `.verification/latest.json`.
Stage state is `pending`, `running`, `passed`, `failed`, or `cancelled`.
Later stages remain pending after failure/cancellation. SIGINT/SIGTERM cancel the
active process group on POSIX, preserve completed results, and return nonzero.
An uncatchable kill cannot write a cancellation record; status reports an
interruption if the recorded runner PID has gone away. Logs can contain local
paths and environment-supplied diagnostics: redact them before sharing.

At hand-offs, report these separately:
- **Implemented:** code exists; do not infer this from dependencies compiling.
- **Verified:** name the passing test/smoke command and current result.
- **Pending/cancelled:** name stages not completed; never count them as passes.

Give estimates from comparable completed runs. A cached metadata-only check is
not a benchmark of full compilation. Confirm before adding a release build to
the normal edit loop. Definition of done: `cargo ci` passes and `cargo smoke`
exits 0. Report platform or display limits instead of claiming unrun checks.

## Logs, profiler and GPU inspection

```sh
RUST_LOG=ca_app=debug,ca_gpu=debug,wgpu=warn,naga=warn cargo run -p ca-app
```

wgpu's built-in helpers accept `WGPU_BACKEND`, `WGPU_VALIDATION`, `WGPU_DEBUG`,
and `WGPU_GPU_BASED_VALIDATION`. Debug builds enable validation by default.
An unavailable optional Vulkan validation layer is distinct from wgpu validation.
Startup logs record the selected adapter/backend and resolved surface format.

F12 toggles the in-app Puffin viewer and collection. Profiling is disabled in
normal operation; Puffin uses its own internal synchronization while enabled.

To capture a frame, build with `cargo build -p ca-app`. In RenderDoc, launch
`target/debug/ca-app` with the repository as working directory. Set a capture key
other than F12 if using the profiler, then capture one frame. Shader/buffer labels
identify the traffic display pipeline, lane layout, and cell storage.

## Tooling changes

Run `python3 -m unittest discover -s scripts -p test_verify.py` for the verification
runner's success/failure/cancellation tests without compiling the app.
Run `cargo check -p ca-dev` and `cargo clippy -p ca-dev -- -D warnings` for the
dependency-free Rust driver. These tests are also included in normal CI stages.
