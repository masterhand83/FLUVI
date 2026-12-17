const palette = ['#f22e2b', '#ffa614', '#f2e626', '#1fd959', '#1a99ff', '#cc40f2'];
const materials = {
  glass: '#1f2e38',
  tyre: '#090909',
  light: '#f2f2f2',
  bar: '#a6a6a6',
  saddle: '#171717',
  steel: '#b7c6ce',
  tail: '#ad233a',
  leather: '#b77545',
};
const tintLevels = { roof: 0.75, shade: 0.68, deep: 0.43, shine: 1.37 };
const previousStyle = {
  name: 'Previous v2',
  summary: 'The previous procedural car and motorcycle, with box-shaped details.',
  tradeoff: 'The car uses four wheels and headlights. The motorcycle uses a tank and handlebars.',
  car: [
    ['M19.5 17H34.5V83H19.5ZM65.5 17H80.5V83H65.5Z', 'tyre'],
    ['M9 22H81V27H91V73H81V78H9Z'],
    ['M32 29H39V71H32ZM57 29H65V71H57Z', 'glass'],
    ['M39 29H57V71H39Z', 'roof'],
    ['M84 27H91V37H84ZM84 63H91V73H84Z', 'light'],
  ],
  bike: [
    ['M6 43.5H32V56.5H6ZM68 43.5H94V56.5H68Z', 'tyre'],
    ['M67 26H73V74H67Z', 'bar'],
    ['M29 37.5H46V62.5H29Z', 'saddle'],
    ['M46 37.5H70V62.5H46Z'],
  ],
};

function paintColor(material, tint) {
  const level = tintLevels[material];
  if (level === undefined) return materials[material] ?? tint;
  const channels = tint.slice(1).match(/../g).map(channel => {
    const value = parseInt(channel, 16);
    return Math.round(level > 1 ? value + (255 - value) * (level - 1) : value * level);
  });
  return `rgb(${channels.join(', ')})`;
}

function specimen(shape, tint, label) {
  const paths = shape.map(([path, material]) =>
    `<path d="${path}" fill="${paintColor(material, tint)}" fill-rule="evenodd"/>`).join('');
  return `<figure class="specimen">
    <svg viewBox="0 17 100 66" aria-hidden="true">${paths}</svg>
    <figcaption class="figure-label">${label}<span title="Front faces right" aria-label="Front faces right">FRONT →</span></figcaption>
  </figure>`;
}

function styleDetails(style, index, baseline) {
  const swatches = palette.map(color => `<span style="background:${color}"></span>`).join('');
  return `
    <p class="style-index">${baseline ? 'REFERENCE · PREVIOUS V2' : `STYLE ${String(index + 1).padStart(2, '0')} / 07`}</p>
    <h2>${style.name}</h2>
    <p class="style-summary">${style.summary}</p>
    <div class="specimens">
      ${specimen(style.car, palette[1], 'Car')}
      ${specimen(style.bike, palette[4], style.bikeLabel ?? 'Motorcycle')}
    </div>
    <div class="swatches" aria-label="Six v2 vehicle tints">${swatches}<small>v2 tints</small></div>
    <p class="tradeoff"><strong>${baseline ? 'Details' : 'Trade-off'}</strong> · ${style.tradeoff}</p>`;
}

const canvas = document.getElementById('map');
const ctx = canvas.getContext('2d');
const zoom = document.getElementById('zoom');
const tickOutput = document.getElementById('tick');
const scaleLine = document.getElementById('scale-line');
const baselineToggle = document.getElementById('baseline');

let activeStyle = pixel;
let tick = 0;
const shapeCache = new WeakMap();
const roadLength = 168;
const roads = [
  { y: -10, lanes: 2, name: 'NORTH WALK' },
  { y: 0, lanes: 4, name: 'CAMPUS LOOP' },
  { y: 11, lanes: 2, name: 'LIBRARY WAY' },
];

// Each lane uses a stable set of occupied cells. Stepping moves those cells
// along the road; the queue in the inner lane makes a dense sample.
const traffic = roads.flatMap((road, roadIndex) =>
  Array.from({ length: road.lanes }, (_, lane) => {
    const direction = lane < road.lanes / 2 ? -1 : 1;
    const vehicles = [];
    let x = lane * 2 + roadIndex * 3;
    while (x < roadLength) {
      const i = vehicles.length;
      vehicles.push({ x, bike: (i + lane) % 4 === 1, tint: palette[(i + 2 * lane + roadIndex) % palette.length] });
      const dense = roadIndex === 1 && lane === 2 && (x % 32) < 17;
      x += dense ? 1 + i % 2 : 3 + (i * 7 + lane) % 5;
    }
    return { road, lane, direction, vehicles };
  }));

function roadPoint(x, y) {
  const angle = Math.atan(-0.31 * Math.cos(x / 15));
  return [x - Math.sin(angle) * y, -4.65 * Math.sin(x / 15) + Math.cos(angle) * y, angle];
}

function mapLine(y) {
  ctx.beginPath();
  for (let x = -roadLength / 2 - 1; x <= roadLength / 2 + 1; x += 0.5) {
    const [px, py] = roadPoint(x, y);
    ctx.lineTo(px, py);
  }
}

function drawRoad({ y, lanes }) {
  mapLine(y);
  ctx.strokeStyle = '#8c9aa8';
  ctx.lineWidth = lanes + 0.12;
  ctx.stroke();
  ctx.strokeStyle = '#161a21';
  ctx.lineWidth = lanes;
  ctx.stroke();
  for (let lane = 1; lane < lanes; lane++) {
    mapLine(y + lane - lanes / 2);
    ctx.setLineDash(lane === lanes / 2 ? [] : [0.54, 0.52]);
    ctx.strokeStyle = '#e6e6e6b0';
    ctx.lineWidth = 0.052;
    ctx.stroke();
  }
  ctx.setLineDash([]);
}

function drawGround() {
  for (const y of [-15.4, -5.1, 5.8, 16.1]) {
    mapLine(y);
    ctx.strokeStyle = '#46647a';
    ctx.lineWidth = 5.5;
    ctx.stroke();

    for (let x = -80; x < 83; x += 9) {
      const [px, py, angle] = roadPoint(x, y);
      ctx.save();
      ctx.translate(px, py);
      ctx.rotate(angle);
      const courtyard = (Math.floor(x / 9) + Math.round(y)) % 3 === 0;
      if (courtyard) {
        ctx.fillStyle = '#426e68';
        ctx.fillRect(-3.4, -1.9, 6.8, 3.8);
        ctx.fillStyle = '#527d70';
        for (const tree of [-2.3, 0, 2.3]) {
          ctx.beginPath();
          ctx.arc(tree, -0.75, 0.43, 0, Math.PI * 2);
          ctx.fill();
        }
      } else {
        ctx.fillStyle = '#526777';
        ctx.fillRect(-3.5, -1.65, 6.5, 3.7);
        ctx.fillStyle = y < 0 ? '#6e7f8d' : '#78848d';
        ctx.fillRect(-3.7, -1.95, 6.5, 3.7);
        ctx.fillStyle = '#546877';
        ctx.fillRect(0.9, -1.5, 1.45, 1.1);
      }
      ctx.restore();
    }
  }

  for (const { y, lanes, name } of roads) {
    for (const x of [-35, -14, 10, 31]) {
      const [px, py, angle] = roadPoint(x, y - lanes / 2 - 0.47);
      ctx.save();
      ctx.translate(px, py);
      ctx.rotate(angle);
      ctx.font = '600 0.52px Oxanium, sans-serif';
      ctx.textAlign = 'center';
      ctx.fillStyle = '#e0e9f5';
      ctx.fillText(name, 0, 0);
      ctx.restore();
    }
  }
}

function drawVehicle(shape, tint, x, y, direction) {
  const [px, py, angle] = roadPoint(x, y);
  if (!shapeCache.has(shape)) {
    shapeCache.set(shape, shape.map(([path, material]) => [new Path2D(path), material]));
  }
  ctx.save();
  ctx.translate(px, py);
  ctx.rotate(angle + (direction < 0 ? Math.PI : 0));
  ctx.scale(0.01, 0.01);
  ctx.translate(-50, -50);
  for (const [path, material] of shapeCache.get(shape)) {
    ctx.fillStyle = paintColor(material, tint);
    ctx.fill(path, 'evenodd');
  }
  ctx.restore();
}

function drawMap() {
  const { width, height } = canvas.getBoundingClientRect();
  const ratio = window.devicePixelRatio;
  const cell = Number(zoom.value);
  const pixelWidth = Math.round(width * ratio);
  const pixelHeight = Math.round(height * ratio);
  if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
    canvas.width = pixelWidth;
    canvas.height = pixelHeight;
  }
  ctx.resetTransform();
  ctx.fillStyle = '#526b88';
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.setTransform(cell * ratio, 0, 0, cell * ratio, canvas.width / 2, canvas.height / 2);
  scaleLine.style.width = `${cell}px`;

  drawGround();
  roads.forEach(drawRoad);
  const style = baselineToggle.checked ? previousStyle : activeStyle;
  for (const { road, lane, direction, vehicles } of traffic) {
    const y = road.y + lane + 0.5 - road.lanes / 2;
    const travel = (tick % roadLength) * direction + roadLength;
    for (const { x, bike, tint } of vehicles) {
      const position = (x + travel) % roadLength - roadLength / 2 + 0.5;
      drawVehicle(bike ? style.bike : style.car, tint, position, y, direction);
    }
  }
}

zoom.addEventListener('change', drawMap);
document.getElementById('step').addEventListener('click', () => {
  tick++;
  tickOutput.textContent = `Step ${String(tick).padStart(2, '0')}`;
  drawMap();
});
new ResizeObserver(drawMap).observe(canvas);
document.fonts.ready.then(drawMap);
