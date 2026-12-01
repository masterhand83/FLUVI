# Spec: Road Appearance — V2 Rust

Status: implemented; native verification passed (2026-12-01).

## Approved product decisions — 2026-12-01

- Native v2 UI, GPU captures, and real-window smoke tests are the test boundary.
- Road resolution controls continuous-road curve approximation, not application
  raster size: Performance permits at most 1 output pixel of approximation error,
  Balanced (default) 0.5 pixels, and Quality 0.25 pixels. Boundaries are antialiased
  at every level. Captures apply the same setting at their own output dimensions.
- Fixed visual views use 0.25×, 1×, 4×, 16×, and 32× fitted zoom. Require no
  background holes inside surfaces, continuous solid lines, and visible dash gaps
  when gaps span at least four output pixels. Reference boundaries permit a
  one-pixel antialiasing margin. Review before/after images for all four shapes.
- Balanced must retain the existing 30 render FPS minimum on the target laptop:
  campus map, 1100 × 850 window, 1,200 frames, with comparable before/after runs.
  Repeated quality changes must release replaced resources without raising limits.
- Colors and resolution are session-only. New and Load retain them. Restart
  restores defaults. No map schema or native preference fields are added.
- Default colors: surface `#161A21`, edges `#8C9AA8`, dividers `#E6E6E6`.

## Problem Statement

Users see pixelated road surfaces and choppy edges, especially on curves. Lane dividers can look continuous even when lane changes are enabled. Users cannot choose separate colors for road edges, road surfaces, and lane dividers, or adjust road rendering quality.

This change targets the FLUVI v2 native Rust application. `ca-app` owns the controls, `ca-core` owns simulation data and geometry, and `ca-gpu` owns road rendering. The v1 web application, Pixi renderer, and Canvas fallback are outside this change.

## Solution

Add three global road color controls to Customization: edges, road surface, and lane dividers. Put one shared road-resolution control in Advanced Settings. This control affects road graphics only.

Draw smooth road surfaces and edges on straight streets, curved streets, Bézier streets, and roundabouts. Always draw the divider between adjacent lanes with opposing travel directions as a continuous solid line, regardless of lane-change probability. Between adjacent lanes with the same travel direction, draw solid dividers when the street's configured lane-change probability is 0%, and dashed dividers when it is greater than 0%.

Color changes, resolution changes, and divider-pattern changes must be visible without reloading or advancing the simulation.

### Approved capability boundaries

| Module id | Responsibility | Depends on |
| --- | --- | --- |
| road-quality | Smooth curves and a shared road-resolution control in Advanced Settings | — |
| road-colors | Separate edge, surface, and divider colors in Customization | — |
| lane-divider-pattern | Always solid between opposing lanes; between same-direction lanes, solid at 0% and dashed above 0% | — |

Approved build order: road-quality → road-colors → lane-divider-pattern.

These are logical responsibilities, not a requirement to create three new runtime modules. All three use the existing road-rendering boundary. There are no dependency cycles.

## User Stories

1. As a map user, I want smooth road curves, so that roads do not appear built from disconnected tiles.
2. As a map user, I want smooth road edges, so that curved roads are easy to follow.
3. As a map user, I want to choose the road-surface color, so that roads fit my preferred color scheme.
4. As a map user, I want to choose the road-edge color, so that road boundaries remain visible against the map background.
5. As a map user, I want to choose the lane-divider color, so that adjacent lanes are easy to distinguish.
6. As a map user, I want the three color controls in Customization, so that road appearance settings are easy to find.
7. As a map user, I want color edits to appear while the simulation is paused, so that I can compare colors without running traffic.
8. As a map user, I want solid dividers between same-direction lanes at 0% lane-change probability, so that the displayed pattern matches the configured setting.
9. As a map user, I want dashed dividers between same-direction lanes above 0% lane-change probability, so that enabled lane changing has a distinct visual pattern.
10. As a map user, I want divider patterns to update when the probability or lane direction changes, so that the map does not show stale information.
11. As a map user, I want divider dashes to follow curves with visible gaps, so that curved lane dividers do not appear continuous.
12. As a map user, I want one road-resolution control in Advanced Settings, so that I can adjust road quality without extra controls in Customization.
13. As a map user, I want road-resolution changes to leave traffic and map geometry unchanged, so that quality settings do not change my experiment.
14. As a map user, I want the same colors and divider rules in the native map view and exported captures, so that captures retain the meaning of my map.
15. As a map editor, I want road selection, handles, and lane-direction cues to keep working, so that appearance changes do not interfere with editing.
16. As a user of either supported language, I want translated labels and help text, so that I can understand the new controls.
17. As a map user, I want a continuous solid divider between opposing lanes at every lane-change probability, so that opposing traffic directions remain distinct.

## Implementation Decisions

### Shared behavior

- Use the existing road geometry and lane boundaries as the source of shape. Do not change simulation cells, street coordinates, lane widths, or hit-test geometry to improve appearance.
- Use validated appearance settings in the native map view and exported captures. Keep UI controls in `ca-app`, simulation data and geometry in `ca-core`, and drawing details in `ca-gpu`.
- Treat edge color as the color of the outer road boundaries, not the selection outline or editor handles.
- Treat divider color as the color of internal lane boundaries. A one-lane street has no internal divider.
- Apply color controls globally to roads. Per-street appearance is outside this version.
- Preserve road coverage, selection outlines, direction cues, labels, scenarios, and vehicle visibility.

### road-quality

- Use one shared road-resolution setting. It must not change the resolution of vehicles, buildings, charts, or the full application.
- Improve curved surface continuity and edge drawing. Increasing raster resolution alone is not sufficient if disconnected cell tiles still produce choppy curves.
- Use consistent lane-boundary paths for solid and dashed lines. Dash gaps must remain visible on curves and across rendering segments.
- Refresh affected GPU road resources and caches when quality changes. Release replaced resources and retain existing resource budgets.
- Do not rebuild unchanged road resources on every animation frame.
- Use the approved resolution levels, zoom checks, and visual thresholds above.

### road-colors

- Provide three labeled color controls in Customization: edges, road surface, and lane dividers.
- Show valid color edits immediately, including while paused. Update existing and newly created roads.
- Validate colors before applying them. Invalid values must not leave partially updated settings or break rendering.
- Use existing localization and accessible form-label patterns.
- Use the approved session-only lifetime above. Do not add saved-map fields or native preference storage.

### lane-divider-pattern

- Read the travel directions of the two lanes next to each internal boundary.
- Always use a continuous solid divider between opposing lanes. This rule takes priority over the street's configured lane-change probability.
- For adjacent same-direction lanes, read the street's configured lane-change probability. Exactly 0% means a solid divider. Every valid positive value means a dashed divider.
- Do not base the pattern on rounded display text. A small positive value still requires dashes between same-direction lanes.
- Do not use a temporary obstacle-response probability to choose the pattern. Existing obstacle-response behavior remains unchanged.
- Update the pattern when the configured probability or either adjacent lane's direction changes, including while paused. Probability changes must never make an opposing-lane divider dashed.
- Keep outer road edges separate from internal divider patterns.
- Do not introduce a manual solid/dashed override.

## Testing Decisions

### Approved test boundary

Use the running native v2 simulator and its existing UI, GPU capture, and real-window smoke-test paths. Check visible behavior in the native map view and exported captures. Use focused Rust tests for settings validation and divider rules. Do not require a browser, the v1 simulator test helper, Canvas, or Pixi.

Good tests check visible results and user actions. Expected colors, probability cases, and visual regions must be defined independently of the drawing implementation. Do not prove correctness only by comparing two calls to the same drawing function.

### Required checks

1. Check that Customization exposes three labeled road color controls and Advanced Settings exposes the shared road-resolution control.
2. Set distinct known colors and check visible surface, edge, and divider regions. Changing one color must not change the other two.
3. Check edits on existing roads and newly created roads while paused and while running.
4. For adjacent same-direction lanes, check solid dividers at 0%, dashed dividers at a small positive probability and at 100%, and both transitions across 0%.
5. Check roads with different probabilities and mixed lane directions in the same scene. Opposing-lane dividers must remain continuous and solid at 0%, a small positive probability, and 100%, including after probability edits. Change lane directions while paused and running, and check that each boundary follows the updated directions. Check that one-lane roads have no internal divider.
6. Check straight, legacy curved, Bézier, and roundabout roads. Curved dashed lines must contain painted sections and visible gaps away from vehicles and overlays.
7. Use fixed camera views and deterministic road fixtures for visual checks. Check the native map view and exported captures. Allow GPU antialiasing differences; do not require byte-identical output across graphics backends.
8. Confirm improved curve continuity against approved before-and-after views and the visual thresholds agreed before implementation.
9. Confirm that color and resolution edits leave road geometry, cell occupancy, configured probabilities, virtual time, and pause state unchanged.
10. Check selection, direction cues, hit testing, overlays, and immediate refresh after geometry edits.
11. Check resource replacement and cache invalidation after repeated appearance changes. Existing memory limits must remain enforced.
12. Check translated labels and keyboard-accessible controls.

### Prior art and test references

- Use `docs/ca-lab/development.md` for native ownership and focused verification commands.
- Use native map-background, control-panel, and capture tests as references for appearance controls and visible output.
- Use native camera, map-interaction, and traffic tests as references for paused edits, lane directions, and unchanged simulation behavior.
- Treat v1 road-surface and cache tests as historical references only. They do not verify the v2 Rust application.

Existing historical pixel snapshots may need reviewed changes because road appearance will change intentionally. Do not delete or weaken unrelated assertions to make the new output pass.

## Acceptance Criteria

- All three approved capabilities work through the native v2 test boundary.
- The native map view and exported captures honor the selected colors. Opposing-lane dividers are always continuous and solid; same-direction dividers follow the configured lane-change probability.
- All supported road shapes use the same appearance rules.
- Changes are visible on the next scheduled render without a simulation step or page reload.
- Curves pass the approved visual checks at the approved quality levels and zoom settings.
- Appearance changes do not alter simulation behavior, geometry, or interaction.
- New UI text is translated in both supported languages.
- Open product decisions below are resolved before implementation.

## Boundaries

- Always: follow the existing Rust crate boundaries, native UI and render-update paths, localization patterns, focused testing practice, and resource budgets.
- Ask first: add dependencies, change saved-map schemas, introduce persistent preferences, change global renderer resolution, or change resource budgets.
- Never: change traffic rules to match divider artwork, modify road geometry as a visual shortcut, edit vendored libraries, or remove failing tests without approval.

## Out of Scope

- Six texture presets: replaced by direct color and resolution controls.
- Per-street color schemes: this version uses global road colors.
- Manual divider-pattern controls: opposing-lane dividers are always solid; same-direction divider patterns follow configured lane-change probability.
- Changes to lane-change logic, obstacle response, traffic rules, or simulation timing.
- Changes to street geometry, cell count, lane width, or editor hit areas.
- Full-application graphics quality controls.
- New textures or graphics changes for vehicles, buildings, and the map background.

## Further Notes

### Resolved questions

1. Which road-resolution levels and default should the control provide? These must have a defined meaning for native GPU road rendering and exported captures.
2. Which zoom levels and image-based thresholds define acceptable curve smoothness? A concrete performance check on the target laptop is also needed before implementation.
3. Should colors and resolution persist across reloads, belong to saved maps, or remain session settings? What should New and Load do with them?
4. Which default edge, surface, and divider colors should be used?

All four questions are resolved by the approved product decisions above.

### Delivery status

The intent, capability boundaries, native test boundary, and product decisions
above are approved. This revision targets the v2 Rust application.

Implementation is complete. Workspace checks, strict Clippy, tooling tests, all
437 Rust tests, and the real-window smoke test passed. One existing ignored
benchmark remains skipped. The 1,200-frame campus comparison retained 60.1 render
FPS at Balanced, above the approved 30 FPS minimum. See
`docs/ca-lab/campus-performance.md` for the measurement and visual fixtures.

No issue tracker or project triage configuration was supplied. This local draft is not published, and no issue label was applied. Run `/setup-matt-pocock-skills` before publication. The published issue must use the `ready-for-agent` label.
