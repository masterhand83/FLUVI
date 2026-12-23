# Minimap CPU benchmark

Run this command twice from the workspace root on an idle machine:

```sh
cargo test --locked -p ca-app --test minimap benchmark::minimap_profile -- --exact --ignored --nocapture
```

The test generates all maps in memory. It needs no display, GPU or map files.
Normal test runs skip the timing loop and check the small and mixed controls.
There is no time limit for a passing result. Compare runs with the same build
profile, machine and display scale.

## Measurement boundaries

`crates/ca-app/tests/minimap/benchmark.rs` warms the egui foreground area
with four empty frames. Each of 20 samples starts with a fresh `Minimap` in
that context. The screen is 800 × 600 points. The minimap is 200 × 130 at
one physical pixel per point. The camera moves from (10, 10) to (30, 20)
with a view width of 100 world units.

1. **Cold/first:** time the first `Minimap::sync` separately from the first
   visible paint. The egui context is already warm.
2. **Unchanged:** reuse the same document, revision, minimap and camera.
3. **Pan:** move the camera before timing the next frame. Keep the revision.
4. **Delete:** switch to a copy with the last street deleted and advance the
   revision. This measures the minimap response to a committed edit. Document
   generation, copying and `delete_street` run before sampling.

Each row reports median/p95 in microseconds for three separate timers:
`sync`, `ui` (the complete `Context::run` with a central panel and
`Minimap::show`) and `tess` (`Context::tessellate` on road shapes only).
The median averages the middle pair. The p95 is the 19th sorted sample.
Filtering, counting and mesh disposal are outside these timers.

Only the minimap draws paths, circles or images in this scene. The panel,
background, viewport and border draw rectangles. Each dot counts as one
point. Image meshes use a non-atlas texture; updates count texture writes
for those meshes only. Keep these boundaries when comparing a cached image
with the vector renderer. The point count measures vector submissions.
It excludes the CPU projection of retained points on a cache miss.

Mesh bytes estimate the vertex and index payload from element counts and
sizes. They exclude texture data. No GPU submission, transfer timing or
whole-application frame timing takes place.

## Baseline before caching

Renderer revision `79dadbfa9931baa51bddcd88e9a6755818397904` with this test
added. AMD Ryzen 7 5700U, Linux 6.8.0-155-generic x86_64, rustc 1.99.1
(`58cf8f9c3`), Cargo test profile (opt-level 1), egui 0.33.3. Both runs
used the command above with `DISPLAY` and `WAYLAND_DISPLAY` unset.

Straight streets have one lane of 250 cells. Rows contain up to ten
streets. The mixed control has a two-lane quadratic curve, a two-lane
roundabout and one dot. Closing both rings adds two points.

### Unchanged road work per frame

| Cells | Lanes | Points | Vertices | Indices | Mesh bytes | Texture updates |
|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | 4 | 1,000 | 4,000 | 17,976 | 151,904 | 0 |
| 10,000 | 40 | 10,000 | 40,000 | 179,760 | 1,519,040 | 0 |
| 100,000 | 400 | 100,000 | 400,000 | 1,797,600 | 15,190,400 | 0 |
| 1,000,000 | 4,000 | 1,000,000 | 4,000,000 | 17,976,000 | 151,904,000 | 0 |
| 79 mixed | 5 | 81 | 324 | 1,422 | 12,168 | 0 |

### CPU time in microseconds, median/p95 (20 samples per run)

| Cells | Phase | Run 1 sync | Run 1 UI | Run 1 tess | Run 2 sync | Run 2 UI | Run 2 tess |
|---:|---|---:|---:|---:|---:|---:|---:|
| 1k | Cold/first | 17.28/20.19 | 13.08/18.59 | 62.18/70.08 | 17.24/31.33 | 13.06/29.36 | 62.10/162.68 |
| 1k | Unchanged | 0.035/0.201 | 13.09/15.24 | 62.05/65.83 | 0.040/0.160 | 13.05/22.33 | 62.07/67.51 |
| 1k | Pan | 0.030/0.040 | 13.02/15.87 | 62.09/66.69 | 0.030/0.050 | 13.12/23.30 | 62.08/67.12 |
| 1k | Delete | 13.19/14.67 | 11.28/13.46 | 47.26/51.81 | 13.12/14.94 | 11.31/12.38 | 47.26/48.42 |
| 10k | Cold/first | 179.58/190.94 | 113.23/136.07 | 1880/2016 | 176.38/181.40 | 102.63/129.16 | 1839/1925 |
| 10k | Unchanged | 0.631/1.222 | 119.26/175.84 | 1921/2130 | 0.266/0.531 | 106.54/126.51 | 1833/2013 |
| 10k | Pan | 0.130/0.381 | 115.13/163.15 | 1929/2048 | 0.030/0.170 | 105.23/122.74 | 1866/1925 |
| 10k | Delete | 175.97/197.04 | 115.74/167.06 | 1739/2089 | 173.84/181.65 | 106.29/124.43 | 1600/1895 |
| 100k | Cold/first | 1743/1820 | 780/877 | 19856/20847 | 1747/1947 | 774/797 | 20033/20635 |
| 100k | Unchanged | 0.786/1.553 | 786/841 | 19843/20346 | 0.561/1.212 | 785/834 | 20019/20713 |
| 100k | Pan | 0.286/0.721 | 784/834 | 19837/20460 | 0.195/0.371 | 779/806 | 19920/20493 |
| 100k | Delete | 1743/1839 | 787/822 | 19825/20481 | 1742/1933 | 770/798 | 20049/20698 |
| 1M | Cold/first | 17496/19480 | 7507/7937 | 160481/165669 | 17416/18619 | 7503/8179 | 152147/158693 |
| 1M | Unchanged | 0.997/1.533 | 7520/7695 | 160409/165624 | 0.822/1.353 | 7446/7544 | 152703/155107 |
| 1M | Pan | 0.340/0.511 | 7483/7622 | 160917/165171 | 0.351/0.551 | 7469/7573 | 153096/159135 |
| 1M | Delete | 17627/18120 | 7477/7675 | 161113/172476 | 17551/18212 | 7462/7667 | 153765/157020 |
| 79 mixed | Cold/first | 4.55/5.07 | 6.58/6.88 | 5.73/5.96 | 4.58/5.04 | 6.60/6.82 | 5.76/6.37 |
| 79 mixed | Unchanged | 0.030/0.060 | 6.44/7.00 | 5.71/6.14 | 0.040/0.080 | 6.48/6.95 | 5.76/6.11 |
| 79 mixed | Pan | 0.020/0.030 | 6.43/6.84 | 5.71/6.04 | 0.030/0.031 | 6.49/7.93 | 5.77/5.92 |
| 79 mixed | Delete | 4.37/4.83 | 6.47/6.98 | 5.67/5.91 | 4.39/4.91 | 6.51/7.37 | 5.72/5.92 |

Both runs produced identical counts. On the largest map, the first paint,
unchanged frame and pan each submitted one million points. Deleting one
lane reduced this to 999,750. On unchanged frames the median sync took
at most 1 µs, while median road tessellation took 153–160 ms.

## Cached road image

`minimap/roads.rs` draws into transparent RGBA8 pixels. Each segment has
round ends. A zero-length segment makes a dot. The distance to the nearest
segment controls coverage across a one-pixel edge. The minimum width is
one logical point, with a floor of one texel when the image size is limited.

The key includes the session revision, shift, logical size, pixel dimensions,
pixels per point, road color and minimum width. Each hit uses one quad.
Only a miss projects lane points or writes pixels. A change at the same
resolution writes the existing texture with `set_partial`. A size change
uses `set` on the same handle. Empty maps and New/Open drop the handle.
During resize, the quad maps the previous world rectangle through the
current fit. If shrinking would reduce a road below one point, a preview
uses a 1.5-point minimum. It can shrink by a further third before another
update. Native width returns after 100 ms without a size change. A change
to geometry, style or display scale bypasses the delay.

### Resolution and memory

Each side is rounded up to a whole pixel. Before allocation, the renderer
limits the density so the longer side fits within 1,024 pixels or the
egui device limit, whichever is smaller. The maximum is **4 MiB per image**
(1,024 × 1,024 × 4 bytes). This is a payload limit. CPU upload data and GPU
storage can coexist. It excludes retained geometry and driver overhead.

| Display scale at 200 × 130 points | Native bytes | 2× supersampled bytes before filtering |
|---|---:|---:|
| 1× | 104,000 | 416,000 |
| 2× | 416,000 | 1,664,000 |

The renderer uses native resolution. On the mixed control at 1×, the native
image and a 2× image averaged over 2 × 2 blocks covered 2,040 pixels in
total (union). The mean absolute alpha difference was 3.84 out of 255.
The maximum was 108.5, so individual edge pixels can differ visibly.
Native sampling keeps the dot, lane ends and ring closure visible and
uses one quarter of the raster memory. To repeat the comparison:

```sh
cargo test --locked -p ca-app --test minimap raster::compare_sampling -- --exact --ignored --nocapture
```

### Cached CPU results

Same machine, compiler, test profile, fixtures and scale as the baseline.
Both runs had 20 samples per phase. Every road mesh had **four vertices,
six indices and 104 bytes**, with zero vector points. First paint and
deletion each queued one 104,000-byte texture write. Unchanged frames and
pan queued none. UI time includes rasterization and queuing the upload on
a miss. GPU transfer time is outside this headless benchmark.

Run 1, microseconds, median/p95:

| Cells | Phase | Sync | UI | Road tessellation |
|---:|---|---:|---:|---:|
| 1k | First | 17.37/18.92 | 74.59/96.87 | 0.41/0.61 |
| 1k | Unchanged | 0.05/0.07 | 5.73/10.85 | 0.37/0.47 |
| 1k | Pan | 0.04/0.05 | 5.62/6.17 | 0.36/0.42 |
| 1k | Delete | 13.11/13.93 | 61.53/63.30 | 0.38/0.46 |
| 10k | First | 171.71/177.17 | 556.06/597.42 | 0.42/1.31 |
| 10k | Unchanged | 0.06/0.15 | 5.88/8.15 | 0.37/0.42 |
| 10k | Pan | 0.04/0.04 | 5.65/5.83 | 0.36/0.38 |
| 10k | Delete | 167.22/172.17 | 541.79/546.57 | 0.40/0.44 |
| 100k | First | 1869/1943 | 5438/6324 | 2.43/5.60 |
| 100k | Unchanged | 0.17/0.40 | 9.19/35.59 | 0.38/0.62 |
| 100k | Pan | 0.04/0.05 | 5.69/6.11 | 0.36/0.39 |
| 100k | Delete | 1713/1772 | 5373/5415 | 1.77/4.47 |
| 1M | First | 19964/21768 | 54276/56689 | 4.62/8.24 |
| 1M | Unchanged | 0.30/0.66 | 26.88/47.89 | 0.43/0.47 |
| 1M | Pan | 0.04/0.05 | 5.80/6.09 | 0.37/0.40 |
| 1M | Delete | 19483/20739 | 54236/56940 | 4.58/8.56 |
| 79 mixed | First | 4.72/5.94 | 60.45/72.30 | 0.40/0.63 |
| 79 mixed | Unchanged | 0.05/0.09 | 5.77/6.17 | 0.35/0.42 |
| 79 mixed | Pan | 0.03/0.05 | 5.61/5.78 | 0.35/0.37 |
| 79 mixed | Delete | 4.53/5.27 | 59.82/67.02 | 0.38/0.43 |

Run 2, one million cells, microseconds, median/p95:

| Phase | Sync | UI | Road tessellation |
|---|---:|---:|---:|
| First | 19729/22751 | 53599/54907 | 4.76/6.57 |
| Unchanged | 0.27/0.35 | 26.05/32.35 | 0.41/0.44 |
| Pan | 0.04/0.05 | 5.90/6.28 | 0.38/0.40 |
| Delete | 19228/19348 | 53562/53744 | 4.74/9.94 |

The first paint and deletion still process all cells. On the million-cell
map each takes about 54 ms in the UI plus 19–20 ms for geometry. For the
79-cell mixed map, first paint costs more than the vector version. Its
median UI time increased from 6.6 to 60–61 µs, while road tessellation
decreased from 5.7 to 0.4 µs.

## Simplified road geometry

`minimap/geometry.rs` keeps compact lane sources in `Minimap::sync`. Straight
lanes retain the first and last cell centers, or one point for a single cell.
Rings calculate bounds from the full cell extrema, choose a segment step from
the projected radius, and retain selected cell centers plus the closing seam.
Bézier lanes simplify their sampled cell centerline with Ramer–Douglas–Peucker.
Legacy curved streets use the full `StreetPlacement::cells` data as a bounded
fallback. Display tolerance is **0.5 physical display pixels**, converted to
world units from the fitted scale and `pixels_per_point`; paths resolve when
that density changes. If enlarging a resize preview would exceed the error
limit, the renderer refines the paths for another 50% growth. Axis-aligned roads
need no refinement. Each lane retains its own path.

At large coordinates, rounding to `f32` can move the middle cell of a
diagonal away from its endpoint chord. If the estimated rounding error
exceeds the tolerance, sample and simplify one lane at a time (at most
2,500 temporary points). The three-cell −45° test at (131072, 0) needs
its middle point at 3×, where the endpoint chord alone misses by 0.735 px.
Rings subtract the rounding allowance before selecting the angular step.

World bounds always come from the full-resolution cell geometry with the
existing 0.75 padding. They do not depend on simplification or retained points.
The synthetic comparison uses independent `StreetPlacement::cells` reference
samples for tight curves, inflections, shifted lanes, a distant diagonal, small and large
roundabouts, short roads, single cells, and legacy curves at 0.5×, 1×, 1.5×, 2×
and 3× display scale. The maximum measured deviation was **0.4982 physical
pixels** on the shifted three-lane curve; every case was within 0.5 pixels, with
no exceptions. Lane endpoints, ring closures, and bounds matched the reference
exactly. Repeat with:

```sh
cargo test --locked -p ca-app --lib minimap::geometry -- --nocapture
```

### Rebuild comparison with 03

Same machine, compiler, test profile, fixtures and 200 × 130 minimap at scale
1 as the cached baseline. The benchmark now prints `sync_endpoints`,
`retained_endpoints`, and `temp_endpoints`. Revision `3be0a5d`, 20 samples per phase,
microseconds median/p95:

| Cells | 03 cold sync | 04 cold sync | 03 first UI | 04 first UI | 03 points | 04 retained | 04 temp |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1k | 17.37/18.92 | 0.49/1.17 | 74.59/96.87 | 29.12/52.39 | 1,000 | 8 | 0 |
| 10k | 171.71/177.17 | 3.08/4.08 | 556.06/597.42 | 29.41/31.97 | 10,000 | 80 | 0 |
| 100k | 1869/1943 | 28.56/35.37 | 5438/6324 | 179.84/188.15 | 100,000 | 800 | 0 |
| 1M | 19964/21768 | 317.02/359.81 | 54276/56689 | 1712.26/1741.77 | 1,000,000 | 8,000 | 0 |
| 79 mixed | 4.72/5.94 | 3.81/3.99 | 60.45/72.30 | 63.68/74.53 | 81 | 53 | 23 |

Repeat measurements for 1M cells (µs, median/p95):

| Revision | Cold sync | First UI | Delete sync | Delete UI |
|---|---:|---:|---:|---:|
| 03 `2a0a4c1` | 20466/25185 | 54408/62744 | 20279/21434 | 54074/62834 |
| 04 `7d4336f` run 1 | 216.59/236.55 | 1682/1836 | 278.27/297.63 | 1688/1789 |
| 04 `7d4336f` run 2 | 220.05/254.04 | 1683/1754 | 281.40/380.24 | 1688/1748 |
| 04 `3be0a5d` with rounding checks | 317.02/359.81 | 1712/1742 | 364.39/412.26 | 1702/1732 |

For mixed, `sync_endpoints` is 1 after sync
because the one straight dot is fixed; resolution-dependent curve and ring
paths resolve on the first paint, producing 53 retained endpoints with a
23-point temporary lane buffer (the curve's 23 cell samples; RDP also uses a
one-byte `bool` per sample and an index stack). For the mixed map without
its dot, sync was 3.88/4.02 and first UI 63.00/67.95 µs. Unchanged and pan
frames still submit one quad with four vertices, six indices and 104 mesh
bytes. Their median UI times on 1M cells were 6.65 and 5.81 µs.

Each point or axis is two `f32` values (8 bytes). For 1M straight cells,
03 retained 8,000,000 bytes of points and allocated 4,000 temporary bytes
per street (250 centers and 250 axes). 04 retains 64,000 bytes and needs
no temporary cell arrays. For the mixed map, retained point bytes fell
from 648 to 424 and peak temporary point and axis bytes from 736 to 184.
These counts exclude vector headers, spare capacity, curve definitions,
simplification bookkeeping and the texture.

Remaining cell-linear fallback: Bézier bounds and path simplification still
visit every cell of each lane, but only retain one lane's temporary samples
(length ≤ 2,500) at a time. Legacy curved streets still call the full
`StreetPlacement::cells` fallback, holding at most `2 × lanes × length`
temporary points (at most 10 lanes × 2,500 cells × 2). Degenerate rings with fewer
than three cells use the direct cell loop. Axis-aligned lanes and normal rings
avoid full cell grids; the million-cell straight fixture stays at 8,000 retained
endpoints.
