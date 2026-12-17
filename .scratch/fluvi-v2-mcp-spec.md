# FLUVI v2: local MCP integration for research and map building

Status: agreed feature definition, with the testing boundary confirmed.

Delivery: local specification only. The user has not authorized implementation or issue publication.

## Problem Statement

Researchers currently use the FLUVI v2 desktop interface to build maps, configure scenarios, run simulations, and inspect results. They must repeat these actions manually or develop their own integration with internal Rust interfaces.

Researchers want to automate these workflows through their chosen agent harness. They also want to combine FLUVI operations with other MCP servers, while retaining control of the map and seeing what the agent is doing.

Researchers need more than remote interface clicks. They need exact observations, explicit experiment inputs, repeatable starts, numerical results, and portable records. They must be able to distinguish an unchanged controlled experiment from a run that includes human intervention.

Users must retain control of their agent permissions and execution policy. They must also retain access to the desktop while agents work. They do not want FLUVI to become an agent harness, impose research quotas, or require a cloud account.

## Solution

Users connect their preferred harness to a local FLUVI MCP server. The first supported clients are OpenCode, Claude Code, Codex, and Google Antigravity. Developers use stdio as the common connection baseline and check compatibility manually in each client.

Researchers use MCP tools to create unsaved projects, import maps, build and edit map elements, configure scenarios, run experiments, inspect live state, analyze metrics, and export research artifacts. Full existing domain capability coverage is in scope for the first release. The earlier proposal to defer map construction was superseded during design.

Users can watch visible experiments in the normal simulation view. They can also run headless experiments without opening a window. A small activity panel shows operations and progress when the desktop is connected. Users can inspect or change the visible working state while an agent works.

Researchers can execute individual runs or explicit batches of scenario-and-seed combinations. FLUVI performs simulation and numerical calculations. The researcher and agent choose the questions, experiment configurations, and interpretation.

Agents cannot save, overwrite, or delete project files through MCP. They can change or delete in-memory map content and create new research artifacts. MCP exports refuse to overwrite existing files. These restrictions do not change the user's native desktop save or export functions.

## User Stories

### Connection and harness choice

1. As a researcher, I want to connect OpenCode to FLUVI, so that I can use my existing research harness.
2. As a researcher, I want to connect Claude Code to FLUVI, so that I can automate experiments with my chosen agent.
3. As a researcher, I want to connect Codex to FLUVI, so that I can use the same simulation tools from that harness.
4. As a researcher, I want to connect Google Antigravity to FLUVI, so that I can work from that environment.
5. As a user, I want the harness to start the local MCP process, so that I can use normal MCP client configuration.
6. As a user, I want to connect to an open FLUVI desktop, so that an agent can work on the map I can see.
7. As a researcher, I want to run FLUVI headlessly, so that unattended experiments do not require a desktop window.
8. As a user, I want to disconnect my harness without closing FLUVI, so that I can continue working manually.
9. As a user, I want local MCP operation without a FLUVI account, so that I can work without a cloud service.
10. As a researcher, I want another MCP server to consume FLUVI results, so that I can combine simulation with other research tools.

### Projects and map construction

11. As a researcher, I want to inspect the loaded project, so that I can understand its map before changing it.
12. As a map builder, I want an agent to use my unsaved edits, so that I can test a map without saving it first.
13. As a map builder, I want an agent to create a blank unsaved project, so that it can build a map from zero.
14. As a user, I want desktop workspace replacement to require an explicit operation, so that creating a headless project does not replace my visible map.
15. As a researcher, I want to import an existing project without modifying its source file, so that I can use it as an experiment input.
16. As a map builder, I want an agent to create straight roads and roundabouts, so that it can construct a road network.
17. As a map builder, I want an agent to edit road geometry and lane settings, so that it can change the network configuration.
18. As a map builder, I want an agent to edit Bézier geometry and supported curve controls, so that it can construct curved roads.
19. As a map builder, I want an agent to create and edit all supported connection types, so that traffic can move through the network.
20. As a map builder, I want an agent to remove roads and connections from the working map, so that it can correct or redesign the network.
21. As a map builder, I want an agent to apply supported bulk road and lane edits, so that it can configure a large map efficiently.
22. As a map builder, I want an agent to create, edit, and remove buildings, so that it can represent the surrounding built environment.
23. As a map builder, I want an agent to configure parking and its street endpoints, so that I can model parking demand and traffic.
24. As a map builder, I want an agent to configure reference images and building images, so that it can use visual source material.
25. As a user, I want invalid map changes to return useful errors, so that the agent can correct its request.

### Scenarios and simulation

26. As a researcher, I want an agent to configure vehicle generation and lane behavior, so that I can compare demand settings.
27. As a researcher, I want an agent to configure weekly hourly generation profiles, so that I can study time-dependent traffic.
28. As a researcher, I want an agent to configure parking capacity and hourly probabilities, so that I can compare parking scenarios.
29. As a researcher, I want an agent to apply and remove supported disruptions, so that I can study blocked traffic cells.
30. As a researcher, I want an agent to control rain and supported flood operations, so that I can compare the implemented weather scenarios.
31. As a researcher, I want an agent to set the simulation date and time, so that I can use explicit temporal conditions.
32. As a researcher, I want an agent to pause, resume, step, and change simulation speed, so that I can control visible execution.
33. As a researcher, I want an agent to use existing vehicle insertion, clearing, and random-fill operations, so that I can configure live traffic.
34. As a researcher, I want an agent to list and load saved scenarios, so that I can reuse existing disruption configurations.
35. As a researcher, I want an agent to import a scenario without storing it automatically, so that temporary research does not change my library.
36. As a researcher, I want explicit scenario-library save and update tools, so that I can retain reusable scenarios.
37. As a user, I want an explicit scenario-library deletion tool, so that I can remove entries through an agent when I permit it.

### Observation and shared control

38. As a researcher, I want a structured map snapshot tool, so that the agent can inspect exact configuration and simulation state.
39. As a researcher, I want a separate image-capture tool, so that the agent can inspect the visual map without choosing a response format.
40. As a researcher, I want snapshots and captures to identify their captured state, so that I can relate images to structured data.
41. As a user, I want an agent to control camera and map presentation settings, so that it can inspect relevant regions.
42. As a user, I want full desktop access while an agent works, so that I can remain involved in the experiment.
43. As a researcher, I want human changes to be observable through MCP, so that the agent can update its understanding.
44. As a researcher, I want optional revision conditions on edits, so that an agent can avoid applying an action to outdated state.
45. As a researcher, I want unconditional actions to remain available, so that the harness can choose its own consistency policy.
46. As a user, I want an activity panel that shows the current operation, so that I can see what FLUVI is doing for the agent.
47. As a user, I want recent completed and failed operations in that panel, so that I can inspect the agent's work.
48. As a user, I want operation progress without an embedded agent chat, so that FLUVI remains a simulation platform.
49. As a user, I want to cancel a FLUVI job from the desktop, so that I can stop work without controlling the harness.

### Research execution and reproducibility

50. As a researcher, I want to run an explicit experiment from the current working configuration, so that I can test an unsaved map.
51. As a researcher, I want a fresh seeded start, so that repeated comparisons do not depend on previous random-number consumption.
52. As a researcher, I want live continuation to be separate from a fresh start, so that I can choose whether to preserve current traffic.
53. As a researcher, I want to specify simulation duration and selected metric roads, so that the experiment measures my intended conditions.
54. As a researcher, I want to compare explicit scenario variants on the same baseline map, so that I can measure their differences.
55. As a researcher, I want to repeat scenarios with explicit seeds, so that I can examine variation across runs.
56. As a researcher, I want an explicit batch tool, so that FLUVI can execute supplied combinations without repeated orchestration calls.
57. As a researcher, I want job identifiers and progress queries, so that long experiments do not depend on one open MCP call.
58. As a researcher, I want cancellation and partial results, so that completed work remains useful after an interruption.
59. As a user, I want optional execution limits under my control, so that I can choose my resource budget.
60. As a researcher, I want headless batch progress in the connected desktop, so that I can observe unattended work.
61. As a researcher, I want to watch a selected run, so that I can inspect its traffic without rendering every batch run.
62. As a researcher, I want execution records to include human and agent changes, so that I can distinguish controlled runs from modified runs.
63. As a researcher, I want each record to identify the input configuration and FLUVI version, so that another researcher can assess the result.
64. As a researcher, I want each record to include the seed and actual simulated duration, so that I can repeat the run.
65. As a researcher, I want failures and cancellation recorded with results, so that incomplete runs cannot be mistaken for completed experiments.

### Analysis and research output

66. As a researcher, I want FLUVI to calculate its supported metrics, so that my agent does not invent numerical results.
67. As a researcher, I want structured results and comparison data, so that another tool can process the measurements.
68. As a researcher, I want to import supported metric files for native analysis, so that I can examine previous runs.
69. As a researcher, I want existing chart and heatmap exports, so that I can inspect and share the measurements.
70. As a researcher, I want map and viewport captures, so that I can retain a visual record of an experiment.
71. As a researcher, I want a self-contained experiment bundle, so that another researcher can repeat the experiment without my original project path.
72. As a researcher, I want export tools to report the created artifact location, so that my harness can pass it to another tool.
73. As a user, I want MCP exports to refuse existing destinations, so that an agent cannot overwrite a project through an export tool.
74. As a user, I want native desktop save and export behavior to remain unchanged, so that MCP restrictions do not limit my manual work.

### Permissions and compatibility

75. As a user, I want to choose which capabilities my agent can use, so that I control read, edit, execution, and persistence access.
76. As a user, I want FLUVI to enforce the granted MCP capabilities, so that hiding a tool description is not the only protection.
77. As a user, I want project save, overwrite, and delete unavailable through MCP, so that agent work does not modify saved project files.
78. As a user, I want in-memory deletion to remain available, so that file protection does not prevent map construction.
79. As a researcher, I want useful tool descriptions and input schemas, so that different harnesses can use the same operations.
80. As a maintainer, I want documented setup instructions for each target harness, so that users can configure the connection correctly.
81. As a maintainer, I want manual compatibility records with client versions, so that support claims reflect an observed workflow.
82. As a researcher, I want essential capabilities exposed as tools, so that my workflow does not require client-specific resource browsing or interface extensions.

## Implementation Decisions

### Scope and terminology

- Developers expose all existing map, simulation, scenario, inspection, and analysis capabilities. They do not limit the first release to experiments on prebuilt maps.
- Developers use the existing domain vocabulary: map document, street, lane, physical cell, connection, building, parking, disruption, scenario library, virtual time, metrics, and capture.
- Developers distinguish a saved project file from an unsaved working map and a research artifact. They also distinguish scenario-library persistence from project persistence.
- Developers expose existing behavior rather than add new traffic or environmental models. For example, the current flood behavior blocks traffic cells; researchers must not receive descriptions that imply a hydraulic model.
- Developers omit unrelated theme and application-preference administration. They include domain presentation controls and map artwork settings.

### Architecture and ownership

- Developers provide a local MCP process that a harness can start through stdio. They support attachment to the native desktop and headless execution through the same public tool contracts.
- Developers introduce one shared application-operation boundary for MCP dispatch, rather than duplicate domain logic in individual transport handlers. They reuse existing session replacement, domain validation, snapshot, analysis, and export interfaces.
- Developers keep traffic rules and deterministic simulation behavior in `ca-core`, rendering in `ca-gpu`, native coordination in `ca-app`, and numeric file analysis in `ca-analysis`. They keep core independent of UI, rendering, and analysis libraries.
- Developers route visible operations through the owner of live simulation state. They do not use a stale UI document as the source of current vehicles or complete metric history.
- Developers preserve bounded, non-blocking messaging and responsive rendering. They keep long simulation loops and slow output work out of the UI hot path. Queue acceptance must be distinguishable from an applied operation.

The shared operation boundary is a design seam, not a requirement for a particular new crate or IPC technology. Developers should choose the smallest implementation that preserves ownership and supports desktop and headless use.

### Tool contracts and capability coverage

| Area | Required coverage |
| --- | --- |
| Projects and streets | Blank project creation; project import; explicit visible-workspace replacement; street and roundabout creation; geometry, curve, lane, and generation edits; bulk edits; supported connections; in-memory removal. |
| Buildings and artwork | Supported building types and images; parking configuration and endpoints; reference images; map background and supported presentation controls. |
| Simulation and scenarios | Transport controls; vehicle operations; virtual time; generation profiles; disruptions; rain and flood operations; scenario capture, import, export, and library operations. |
| Observation | Structured document and live-state snapshots; metrics and parking state; image captures; revision information; activity and job status. |
| Research and analysis | Seeded starts; live continuation; single runs; explicit batches; native analysis; supported data, chart, heatmap, and image exports; portable experiment bundles. |

- Developers use `project_new` for blank unsaved project creation. They provide a separate explicit operation to replace the visible workspace. Headless creation must not implicitly replace the desktop map.
- Developers provide separate structured-state and image tools. The proposed names are `map_snapshot` and `map_capture`; the agent does not select a format in one overloaded tool.
- Developers describe exact input units, coordinate systems, and index conventions. Existing UI forms use mixed conventions, so MCP schemas must not leave these ambiguous.
- Developers prevent silent retargeting after topology edits or session replacement. Mutable internal indices are not sufficient as unqualified persistent object identities. The implementation may use revision-scoped references or another small, explicit identity contract.
- Developers return structured validation and execution errors. They do not report an unapplied queued edit as a completed map change, silently drop a full-queue request, or mutate state after failed validation.

The specification fixes tool capabilities and the named creation/observation operations. It does not prescribe every tool name, parameter shape, or one-tool-per-button mapping.

### Working state and shared control

- Researchers use the currently loaded configuration, including accepted unsaved edits, unless they explicitly choose another input.
- Researchers execute experiments against unsaved working state. Developers do not introduce a project save as an experiment prerequisite or require a separate experiment viewer.
- Users retain full desktop interaction. Developers do not add an exclusive agent mode or automatically pause research merely because the user interacts with FLUVI.
- Developers attach state identity to observations and allow optional revision conditions on mutations. A failed condition returns a state-changed result without applying that mutation; unconditional operations remain available.
- Developers record changes relevant to an experiment and expose the actual configuration used. They must not label a manually changed run as an unchanged controlled comparison.

Developers must distinguish configuration changes from normal simulation advancement. The current geometry/configuration revision does not cover every mutation, and a single unchecked counter cannot supply the complete observation contract. Captures and structured snapshots requested for the same observation must identify the same captured state; independent observations may identify different states.

### Permissions and persistence

- Users select the MCP capabilities they grant. Developers enforce those choices at the operation boundary without adding a separate mandatory approval for every action.
- Developers expose no MCP operation that saves, overwrites, or deletes a project file. This exclusion applies even when another capability could otherwise reach a generic file writer.
- Developers allow supported in-memory removal and replacement. Removing a road, clearing traffic, or explicitly replacing the visible workspace is different from deleting a project file.
- Developers allow new research artifacts in a user-approved output location. MCP writers must refuse existing destinations without a check-then-write overwrite race. Exporting a new configuration inside a research bundle is allowed; rewriting the source project is not.
- Developers apply no-overwrite behavior to MCP output only. They keep native user-operated save and export behavior intact.

Researchers can explicitly save, update, and delete scenario-library entries when permitted. Developers separate scenario import into working state from persistent library storage, even though the current desktop import flow stores the scenario automatically.

Users control their harness and any independent filesystem tools. The MCP restrictions do not constitute a filesystem sandbox for the whole agent. Developers must state that boundary in setup guidance.

### Experiment execution and numerical results

- Researchers request fresh seeded runs or live continuation as separate operations. A fresh run reconstructs the intended initial traffic state, clock, random-number state, and metric history from explicit experiment inputs.
- Researchers define batches as supplied scenario-and-seed combinations. FLUVI executes them; the agent and researcher choose hypotheses and interpret findings.
- Developers preserve the common baseline across controlled comparisons instead of carrying live traffic or consumed random state from one run into the next.
- Developers calculate simulation metrics and supported analysis inside FLUVI. They return units, selected roads, actual duration, and completion status with numerical results.
- Developers support cancellation and user-configurable limits without imposing fixed research quotas. Existing validation, queue capacity, and real resource failures remain technical constraints and must be reported accurately.

The existing scenario-time reset is not a fresh seeded restart because it does not rewind random state. Developers must not reuse that behavior under a reproducibility claim. Map JSON stores configuration rather than a live checkpoint, and the scenario library does not contain the complete experiment configuration.

### Jobs and observability

- Developers return job identifiers for long work and provide progress, result retrieval, and cancellation operations. One MCP call does not need to remain open for an entire experiment.
- Developers show current and recent operations in a small desktop activity panel. They display execution information rather than private agent reasoning or an embedded agent conversation.
- Researchers can see headless batch progress when the desktop is connected and can watch a selected run. Developers do not require every headless run to render or introduce a complex workspace manager.
- Users can cancel from MCP or the connected desktop. Developers retain completed results when a later run fails or is cancelled and identify partial output accurately.
- Developers report supported backend capabilities. Pure headless simulation and numerical analysis must not require a native window; a requested image capture must report any rendering requirement rather than silently return the wrong kind of result.

Developers must document job ownership and shutdown behavior. This specification does not promise that headless jobs survive process termination. A client tool-call timeout must not be treated as successful cancellation, and a harness disconnect must not close an independently running desktop.

### Experiment records and bundles

- Researchers receive a machine-readable record of map configuration, scenario inputs, initial conditions, seed, FLUVI version, metric selection, and requested execution.
- Researchers receive actual tick progress and simulated duration, relevant human and agent changes, and final completion or interruption status.
- Researchers can export these records together with numerical results and the inputs needed for another researcher to reconstruct the run without the original project path.
- Developers include required local artwork or otherwise identify unavailable dependencies. A bundle must not claim to be self-contained while silently requiring an external image or local file.
- Developers preserve the existing project format where possible and add an explicit experiment-record/bundle schema. They do not treat an existing narrow scenario entry or current configuration-only map export as a complete live-state checkpoint.

Researchers can expect repeatability for the same supported implementation and explicit initial conditions after verification. Developers must not promise identical outcomes across different FLUVI versions or platforms without evidence. Recorded interventions must remain distinguishable from an uninterrupted controlled run.

### Client compatibility

- Developers use stdio and the documented MCP initialization and tool contracts as the common baseline. They keep essential operations accessible through tools.
- Developers provide separate configuration instructions for OpenCode, Claude Code, Codex, and Google Antigravity. They verify the client documentation again during implementation rather than copy assumptions between clients.
- Developers use supported structured results and image delivery. They do not require resource-only access, custom client interfaces, elicitation, or push events for an essential workflow.
- Developers check each client manually and record the client version and observed workflow. Documentation review alone is not a completed compatibility check.
- Developers do not build automated suites that launch or control the four agent harnesses.

## Testing Decisions

### Confirmed test boundary

The user confirmed the public MCP interface, backed by real FLUVI operations, as the main feature-test boundary. Developers should use one reusable test client against that boundary for desktop and headless behavior, rather than add separate test seams for each tool or agent harness.

Developers test external behavior with independently expected results. They inspect observable map state, returned measurements, created artifacts, and error outcomes. They do not assert private queue layouts, internal function calls, or a value against another value calculated by the implementation under test.

The automated checks below are FLUVI protocol and behavior checks. They are not automated OpenCode, Claude Code, Codex, or Antigravity tests.

### Modules and behavior to verify

| Area | Required observable checks |
| --- | --- |
| MCP dispatch and application operations | Discover supported tools; reject invalid input; enforce granted capabilities; distinguish accepted work from applied work; report errors without silent mutation. |
| Working maps and sessions | Use accepted unsaved edits; create a blank project without replacing the desktop; require explicit desktop replacement; exercise representative street, connection, building, parking, and scenario operations. |
| Live observations and changes | Read actual live traffic; associate captures and snapshots with the captured state; detect human changes; reject stale conditional edits without mutation; permit unconditional actions. |
| Research execution | Reconstruct a fresh seeded baseline; complete the requested ticks; compare explicit scenarios; execute batches; report progress; cancel work; retain completed partial results. |
| Persistence and output | Keep source project bytes unchanged; refuse MCP output collisions; leave user-operated exports unchanged; separate scenario import from library storage; produce usable experiment bundles. |

Developers use focused domain tests only where the shared boundary cannot establish a rule efficiently. They preserve independent CPU-oracle checks for any changed simulation rule. This feature does not itself authorize new traffic rules or kernels.

### Test examples and expected evidence

1. A test client imports a small known map, changes one road, and reads a snapshot. The test checks the independently specified geometry and confirms that the source file bytes did not change.
2. A test client observes a map, a human-equivalent action changes it, and the client submits an edit using the old revision. The test checks a state-changed response and confirms that the rejected edit did not apply.
3. A test client starts a fresh seeded run twice from the same baseline. The test checks both restart behavior and known expected tick outcomes. Equality between two runs alone is insufficient evidence that either run is correct.
4. A test client requests a batch, cancels during a later run, and retrieves results. The test checks completed-run retention and an accurate cancelled or partial status.
5. A test client exports to an existing destination. The test checks that the original bytes remain unchanged and that the client receives an actionable collision error.

Developers also verify that source-file aliases cannot bypass MCP export protection, that scenario-library writes occur only through explicit permitted operations, and that bundles can reconstruct the recorded input without the original project path.

### Existing test patterns to reuse

- Developers can follow the map-session tests for parse-before-replacement behavior, unchanged state after invalid loads, and coordinated reset behavior.
- Developers can follow the street, connection, parking, disruption, and traffic tests for domain validation and independent expected state.
- Developers can follow capture tests for decoded pixel checks and snapshot-time rendering. They should not substitute “returned bytes are nonempty” for an image check.
- Developers can follow complete-export tests for archive members, complete sample history, and decoded output. They can use native analyzer tests for known numerical fixtures.
- Developers retain the documented focused verification, CI, and native windowed smoke requirements. A successful compile does not establish live integration or desktop responsiveness.

### Manual harness compatibility

For each target harness, a maintainer manually connects to FLUVI and completes this sequence:

1. Discover tools and inspect the map.
2. Apply an in-memory map change and observe it in the connected desktop.
3. Run an explicit seeded experiment and inspect progress.
4. Retrieve a structured snapshot and an image capture.
5. Retrieve results and export a new research artifact.

The maintainer records client versions, setup details, and failures. They also check headless startup, cancellation, and desktop survival after harness disconnection. No automatic harness-launching test infrastructure is required.

## Out of Scope

- Developers will not add a remote or publicly exposed MCP service, cloud hosting, FLUVI accounts, or remote authentication in this release.
- Developers will not host an agent, manage its model, add an embedded chat harness, or display private agent reasoning.
- Developers will not expose project-file save, overwrite, or delete, general filesystem mutation, or unrestricted application administration through MCP.
- Developers will not add mandatory research quotas, an exclusive agent mode, automatic hypothesis selection, or a built-in autonomous optimization system. Agents may orchestrate supported tools for their own searches.
- Developers will not add new traffic or hydraulic models, a general persisted live-checkpoint system, cross-version deterministic guarantees, automatic testing of external harnesses, or a complex workspace manager as prerequisites.

Users retain their normal native save and export functions. Agents may remove in-memory map elements and explicitly maintain the scenario library. Neither behavior is excluded by the project-file protection rule.

## Further Notes

### Existing foundations and gaps

Maintainers already have a native Rust desktop, a CPU simulation core, typed internal edit operations, coherent export snapshots, map replacement coordination, native analysis, and export builders. They do not yet have a public MCP interface or a general headless research service.

Maintainers must address live-state ownership, applied-operation results, complete change tracking, safe object targeting after topology changes, seeded restarts, and research-record completeness. These are implementation requirements rather than reasons to reduce the agreed tool coverage.

Maintainers should keep visible execution in the existing simulation view and use current domain validators. They should prefer a small shared operation boundary over a parallel implementation of the editor.

### Limits of this specification

The user confirmed product behavior and the testing boundary. Exact tool schemas, crate placement, desktop attachment IPC, job shutdown details, and artifact schema fields remain implementation-design work within these constraints. Developers must not present unverified client support or cross-platform determinism as established facts.

The repository inspection did not identify a dedicated domain glossary or an MCP architecture decision record. This specification uses current crate and development-guide terminology.

### Local delivery and future publication

The user requested this specification in `.scratch`. No issue was created and no tracker label was applied.

Before later issue publication, the user should run `/setup-matt-pocock-skills` if the project issue tracker and triage vocabulary have not been configured. A published implementation issue should receive the `ready-for-agent` label required by the specification workflow.

The user has authorized this specification only. Developers need a separate instruction before implementation.
