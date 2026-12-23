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
with the vector renderer. Update the vector-specific control expectations
when the road representation changes.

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
