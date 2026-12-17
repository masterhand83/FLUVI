const icons = {
  bars: '<path d="M5 19v-7m7 7V4m7 15V8"/>',
  chevron: '<path d="m6 9 6 6 6-6"/>',
  right: '<path d="m9 6 6 6-6 6"/>',
  left: '<path d="m15 6-6 6 6 6"/>',
  map: '<path d="m3 6 6-3 6 3 6-3v15l-6 3-6-3-6 3zm6-3v15m6-12v15"/>',
  pin: '<path d="M19 10c0 5-7 10-7 10S5 15 5 10a7 7 0 0 1 14 0Z"/><circle cx="12" cy="10" r="2"/>',
  roads: '<path d="M9 4 5 20m10-16 4 16M12 4v3m0 3v3m0 3v4"/>',
  down: '<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>',
  heat: '<path d="M8 20c-7-4 3-8 0-14m5 14c-7-4 3-8 0-14m5 14c-7-4 3-8 0-14"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v6m0-10h.01"/>',
  density: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M12 4v16M4 12h16"/>',
  flow: '<path d="M4 7h15m-4-4 4 4-4 4M20 17H5m4-4-4 4 4 4"/>',
  net: '<path d="m3 15 5-6 4 6 5-9h4m-4 0v4"/>',
  speed: '<path d="M5 18a9 9 0 1 1 14 0M12 14l4-5"/><circle cx="12" cy="14" r="1"/>',
  entropy: '<circle cx="6" cy="6" r="2"/><circle cx="18" cy="12" r="2"/><circle cx="7" cy="18" r="2"/><path d="m8 7 8 4m0 2-7 4"/>',
  file: '<path d="M5 3h9l5 5v13H5zM14 3v5h5M8 13h8m-8 4h8"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 6v6l4 2"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
};

function icon(name) {
  return `<svg class="icon ${name}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65"
    stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[name]}</svg>`;
}

const metrics = [
  { key: 'density', name: 'Road occupancy', term: 'Density', unit: '%', color: '#56b4e9', precision: 2,
    help: 'Percent of road space occupied by vehicles.' },
  { key: 'net', name: 'Vehicle count change', term: 'Net population-change rate', unit: ' veh/s', color: '#ffc45e', precision: 2,
    help: 'How fast the vehicle count changes. A negative value means the count is falling. Unit: vehicles per second.' },
  { key: 'speed', name: 'Vehicles moving', term: 'Estimated speed', unit: '%', color: '#53d9af', precision: 2,
    help: 'Estimated percent of vehicles that have room to move. This is not a speed in km/h.' },
  { key: 'flow', name: 'Traffic flow', term: 'Estimated throughput', unit: ' veh/s', color: '#ec9acb', precision: 2,
    help: 'Estimated flow from road occupancy and the share of vehicles moving. Unit: vehicles per second.' },
  { key: 'entropy', name: 'Traffic pattern variety', term: 'Shannon transition entropy', unit: ' bits', color: '#ff9a72', precision: 3,
    help: 'How varied the patterns of occupied and empty cells are. More bits means more variety.' },
];
const roads = [
  { name: 'Campus Avenue', x1: 44, y1: 249, x2: 702, y2: 249, lx: 373, ly: 285, density: 19.5, speed: 76, phase: 1 },
  { name: 'Library Lane', x1: 248, y1: 42, x2: 248, y2: 249, lx: 248, ly: 22, density: 11.5, speed: 91, phase: 2 },
  { name: 'Oak Street', x1: 492, y1: 249, x2: 492, y2: 424, lx: 548, ly: 359, density: 26.5, speed: 67, phase: 3 },
];
const lastSample = 63;
const initialRoads = roads.map(() => true);
const modal = document.querySelector('#modal');
const notice = document.querySelector('#notice');
const mapCanvas = document.querySelector('#map-canvas');
const mapTools = document.querySelector('#map-tools');
document.querySelector('#section-heading').innerHTML = `${icon('bars')} Simulation Metrics ${icon('chevron')}`;
let state;
let repaint;
let clearNotice;
let head = lastSample;
let playing = true;

function resetVariant() {
  state = { included: state?.included ?? initialRoads.slice(), draft: null, picking: false,
    heat: state?.heat ?? false, metric: state?.metric ?? 0, reference: state?.reference ?? 1, hover: null };
  say('');
  if (modal.open) modal.close();
  renderMap();
}

// Fixed demo recordings give every variant the same sample window.
function recordedRoad(road, sample) {
  const elapsed = sample - lastSample;
  const wave = (rate) => Math.sin(elapsed * rate) * Math.sin(sample * .39 + road.phase);
  const density = road.density + wave(.15) * 1.3;
  const speed = road.speed + wave(.26) * 8;
  return [density, -.5 + wave(2.65) * 2.1, speed, density * speed / 1000, 1.04 + road.phase * .11 + wave(.10) * .12];
}

function recording(end = head) {
  const selected = roads.filter((_, index) => state.included[index]);
  if (!selected.length) return [];
  return Array.from({ length: lastSample + 1 }, (_, i) => {
    const sample = end - lastSample + i;
    const entries = selected.map(road => recordedRoad(road, sample));
    return metrics.map((metric, i) => {
      const sum = entries.reduce((total, row) => total + row[i], 0);
      return Number((sum / entries.length).toFixed(metric.precision));
    });
  });
}

function timestamp(sample) {
  const seconds = 9 * 3600 + 14 * 60 + 8 + (sample - lastSample) * 2;
  return new Date(seconds * 1000).toISOString().slice(11, 19);
}

function formatted(metric, value) {
  return Number.isFinite(value) ? value.toFixed(metric.precision) + metric.unit : '—';
}

function action(name, text, glyph = '', kind = '', attributes = '') {
  return `<button type="button" class="button ${kind}" data-action="${name}" ${attributes}>${glyph ? icon(glyph) : ''}${text}</button>`;
}

function scopeText() {
  const count = state.included.filter(Boolean).length;
  return count === roads.length ? 'All 3 roads' : `${count} of 3 roads`;
}

function empty() {
  return '<p class="empty">No roads included. Choose at least one road to see measurements.</p>';
}

function heatSwitch() {
  return `<label class="layer">${icon('heat')}<span>Heat colors on main map</span>
    <input type="checkbox" data-heat ${state.heat ? 'checked' : ''}></label>`;
}

function mapActions() {
  return `<div class="stack tight">${heatSwitch()}
    ${action('heatmap', 'Open density heatmap', 'map')}
    ${action('pick', state.picking ? 'Finish choosing roads' : 'Choose roads on map', 'pin', state.picking ? 'primary' : '')}</div>`;
}

function heatLegend() {
  return '<div class="heat-legend hint"><span>Fewer</span><span class="heat-ramp"></span><span>More vehicles nearby</span></div>';
}

function mapDrawing({ heat = state.heat, picking = false, className = '' } = {}) {
  return `<svg class="map-svg ${className}" viewBox="0 0 750 455" ${picking ? 'role="group" aria-label="Choose roads on the map"' : 'role="img" aria-label="Campus loop sample map"'}>
    <g fill="#a9a0bd" stroke="#bfb6d0" stroke-width="2">
      <rect x="58" y="62" width="150" height="149" rx="12"/><rect x="286" y="67" width="173" height="144" rx="12"/>
      <rect x="512" y="82" width="137" height="130" rx="12"/><rect x="88" y="302" width="325" height="102" rx="14"/>
      <rect x="530" y="302" width="140" height="111" rx="12"/>
    </g>
    <path d="M77 227h600M269 50v175M470 278v130" fill="none" stroke="#c2bad2" stroke-dasharray="3 6" stroke-width="3"/>
    <g fill="#716589" stroke="#d6c6de" stroke-width="2">
      <path d="M80 93h93v81h-44v16H80z"/><rect x="307" y="89" width="126" height="85" rx="4"/>
      <path d="M534 106h90v79h-90z"/><rect x="122" y="315" width="109" height="71" rx="4"/>
      <path d="M285 324h99v58h-99z"/>
    </g>
    <g fill="#6a867f" stroke="#e0d6e9" stroke-width="2">
      ${[[191, 190], [191, 163], [320, 191], [351, 192], [415, 192], [606, 201], [116, 204],
        [248, 354], [248, 375], [554, 326], [577, 326], [597, 326], [622, 326], [643, 326], [607, 384], [631, 384]]
        .map(([x, y]) => `<circle cx="${x}" cy="${y}" r="7"/>`).join('')}
    </g>
    <text class="building-label" x="124" y="137" text-anchor="middle">Library</text>
    <text class="building-label" x="370" y="135" text-anchor="middle">Science Hall</text>
    <text class="building-label" x="580" y="149" text-anchor="middle">Studio</text>
    <text class="building-label" x="176" y="354" text-anchor="middle">Campus Center</text>
    <g fill="none" stroke-linecap="round">${['road-bed', 'road-fill', 'lanes'].map(style =>
      roads.map(road => `<line class="${style}" x1="${road.x1}" y1="${road.y1}" x2="${road.x2}" y2="${road.y2}"/>`).join('')).join('')}</g>
    ${roads.map((road, index) => {
      const point = (fraction, side) => [
        road.x1 + (road.x2 - road.x1) * fraction + (index ? side : 0),
        road.y1 + (road.y2 - road.y1) * fraction + (index ? 0 : side),
      ];
      const positions = [
        [.04, .08, .12, .18, .23, .26, .29, .33, .37, .48, .54, .60, .69, .74, .83, .91],
        [.08, .23, .39, .62, .78],
        [.04, .11, .17, .33, .42, .49, .53, .60],
      ][index];
      const vehicles = positions.map((position, i) => {
        const lane = i % 3 === 0 ? -6 : 6;
        const distance = (head - lastSample) * (index ? .019 : .012) * Math.sign(lane);
        return { position: ((position + distance) % 1 + 1) % 1, lane };
      });
      const span = Math.hypot(road.x2 - road.x1, road.y2 - road.y1);
      const cars = vehicles.map((vehicle, i) => {
        const [x, y] = point(vehicle.position, vehicle.lane);
        const nearby = vehicles.filter(other => other.lane === vehicle.lane &&
          Math.abs(other.position - vehicle.position) * span <= 35).length;
        const color = heat ? ['#79d6ab', '#f2cf7b', '#f28c81'][Math.min(nearby, 3) - 1]
          : ['#a6d9ec', '#edaccb', '#fff1c1', '#c6ace9', '#a6c8a8'][i % 5];
        return `<rect width="${heat ? 7 : 11}" height="5" rx="${heat ? 0 : 1.7}" x="-5" y="-2.5"
          fill="${color}" transform="translate(${x} ${y}) rotate(${index ? 90 : 0})"/>`;
      }).join('');
      const line = `x1="${road.x1}" y1="${road.y1}" x2="${road.x2}" y2="${road.y2}"`;
      const included = state.included[index];
      return `${cars}${picking ? `<line class="pick-outline" ${line} stroke="${included ? '#8cdec3' : '#ff9b9f'}"
          ${included ? '' : 'stroke-dasharray="7 5"'} opacity=".85"/>` : ''}
        ${!className ? `<text x="${road.lx}" y="${road.ly}" text-anchor="middle">${road.name}</text>` : ''}
        ${picking ? `<line class="road-hit" ${line} tabindex="0" role="button" aria-pressed="${included}"
          aria-label="${road.name}" data-road="${index}"><title>${road.name} · ${included ? 'Included' : 'Excluded'}</title></line>` : ''}`;
    }).join('')}
  </svg>`;
}

function renderMap() {
  mapCanvas.innerHTML = mapDrawing({ picking: state.picking });
  mapTools.hidden = !state.picking;
  if (state.picking) {
    mapTools.innerHTML = `<div class="card stack tight"><strong>Choose roads · ${scopeText()}</strong>
      <p class="hint">Select a road to include or exclude it.<br>Solid green: included. Dashed red: excluded.</p>
      ${action('pick', 'Done', 'check', 'small')}</div>`;
  }
}

function refresh(control) {
  const exportsOpen = stage.querySelector('.tools-exports')?.open ?? false;
  repaint();
  stage.querySelector('.tools-exports').open = exportsOpen;
  if (control?.dataset.action) {
    const replacement = [...stage.querySelectorAll('button')].find(element =>
      element.dataset.action === control.dataset.action && element.dataset.value === control.dataset.value);
    replacement?.focus({ preventScroll: true });
  }
}

function say(message) {
  const previousLink = notice.querySelector('a[download]');
  if (previousLink) URL.revokeObjectURL(previousLink.href);
  notice.textContent = message;
  clearTimeout(clearNotice);
  clearNotice = setTimeout(() => { notice.textContent = ''; }, 4500);
}

function openModal(title, body) {
  modal.innerHTML = `<div class="stack"><header class="row between">
    <h2 id="modal-title">${title}</h2>${action('close', 'Close', 'close', 'small quiet')}</header>${body}</div>`;
  modal.setAttribute('aria-labelledby', 'modal-title');
  if (!modal.open) modal.showModal();
}

function roadChecklist() {
  return `<div class="row">${action('all', 'All roads', '', 'small')}${action('none', 'No roads', '', 'small')}</div>
    <div class="rule">${roads.map((road, index) => `<label class="check-row">
      <input type="checkbox" name="road" value="${index}" ${state.draft[index] ? 'checked' : ''}>${road.name}</label>`).join('')}</div>
    ${action('apply', 'Apply road selection', 'check', 'primary')}`;
}

function exportOptions() {
  const options = [
    ['csv', 'Spreadsheet data', 'CSV · Latest 64 samples', 'file'],
    ['json', 'Recent data', 'JSON · Latest 50 samples', 'file'],
    ['images', 'Charts and heatmap', 'ZIP · Seven PNG images', 'bars'],
    ['complete', 'Complete export', 'ZIP · Data, charts, map and summary', 'down'],
  ];
  return state.included.some(Boolean) ? `<div class="stack tight">${options.map(([id, title, hint, glyph]) =>
    action(id, `<span class="summary-text"><strong>${title}</strong><span class="hint">${hint}</span></span>`, glyph)).join('')}</div>` : empty();
}

function setPicking(enabled, control) {
  state.picking = enabled;
  refresh(control);
  renderMap();
  if (enabled) {
    mapCanvas.querySelector('[data-road]').focus({ preventScroll: true });
    if (innerWidth <= 640) mapCanvas.scrollIntoView({ block: 'center' });
  } else {
    stage.querySelector('[data-action="pick"]')?.focus({ preventScroll: true });
  }
}

function toggleRoad(index) {
  state.included[index] = !state.included[index];
  refresh();
  renderMap();
  mapCanvas.querySelector(`[data-road="${index}"]`).focus({ preventScroll: true });
}

const commands = {
  playback: control => {
    playing = !playing;
    updatePlayback(control);
  },
  about: () => openModal('What the measurements mean', `<div class="card"><strong>Underused roads</strong>
    <p class="hint">The sample run has low road occupancy and low traffic flow.</p></div><div class="stack">${metrics.map(metric =>
    `<div><strong>${metric.name}</strong><p class="hint">${metric.help} (${metric.term})</p></div>`).join('')}</div>`),
  roads: () => {
    state.draft = state.included.slice();
    openModal('Choose roads for charts', `<p class="hint">Only these roads contribute to the measurements. The map view stays the same.</p>${roadChecklist()}`);
  },
  all: () => setChecklist(true),
  none: () => setChecklist(false),
  apply: () => {
    state.included = state.draft;
    modal.close();
    refresh();
    renderMap();
    stage.querySelector('[data-action="roads"]')?.focus({ preventScroll: true });
    say(`Charts updated · ${scopeText()}`);
  },
  pick: control => {
    if (modal.open) modal.close();
    setPicking(!state.picking, control);
  },
  heatmap: () => openModal('Density heatmap', `<p class="hint">Colors show how many vehicles are near each other. This view shows all three roads.</p>
    ${mapDrawing({ heat: true, className: 'heat-preview' })}${heatLegend()}`),
  close: () => modal.close(),
  metric: control => {
    const next = Number(control.dataset.value);
    if (next === state.reference) state.reference = state.metric;
    state.metric = next;
    state.hover = null;
    refresh(control);
  },
  csv: () => exportDemo('csv'),
  json: () => exportDemo('json'),
  complete: () => exportDemo('complete'),
  images: () => openModal('Export seven images', `<label class="stack tight">Image language
    <select class="button" id="image-language"><option value="en">English</option><option value="es">Español</option></select></label>
    ${action('image-ready', 'Download images (ZIP)', 'down', 'primary')}`),
  'image-ready': () => exportDemo('images', document.querySelector('#image-language').value),
  analyze: () => openModal('Analyze a saved file', `<p class="hint">Open a FLUVI metrics CSV or JSON file to see its sample count and average values.</p>
    <input type="file" aria-label="Open metrics CSV or JSON" accept=".csv,.json" data-analyzer>
    ${action('sample-file', 'Use sample recording', 'file')}<div class="stack tight" id="analysis-result" aria-live="polite"></div>`),
  'sample-file': () => showAnalysis(recording()),
};

function setChecklist(checked) {
  state.draft.fill(checked);
  modal.querySelectorAll('input[name="road"]').forEach(input => { input.checked = checked; });
}

document.addEventListener('click', event => {
  const button = event.target.closest('[data-action]');
  if (button) commands[button.dataset.action](button);
  const road = event.target.closest('[data-road]');
  if (road) toggleRoad(Number(road.dataset.road));
  if (event.target === modal) {
    const bounds = modal.getBoundingClientRect();
    if (event.clientX < bounds.left || event.clientX > bounds.right ||
        event.clientY < bounds.top || event.clientY > bounds.bottom) modal.close();
  }
});

document.addEventListener('keydown', event => {
  if (state.picking && !modal.open && event.key === 'Escape') setPicking(false);
  if (event.target.matches('[data-road]') && ['Enter', ' '].includes(event.key)) {
    event.preventDefault();
    toggleRoad(Number(event.target.dataset.road));
  }
});

document.addEventListener('change', async event => {
  const input = event.target;
  if (input.matches('[data-heat]')) {
    state.heat = input.checked;
    renderMap();
  }
  if (input.matches('[data-reference]')) {
    state.reference = Number(input.value);
    state.hover = null;
    refresh();
    stage.querySelector('[data-reference]').focus({ preventScroll: true });
  }
  if (input.name === 'road') state.draft[Number(input.value)] = input.checked;
  if (input.matches('[data-analyzer]') && input.files.length) {
    const file = input.files[0];
    const result = document.querySelector('#analysis-result');
    try {
      if (file.size > 16 * 1024 * 1024) throw new Error('File too large');
      const text = await file.text();
      if (result.isConnected && modal.open && input.files[0] === file) {
        showAnalysis(analyzerRows(text, file.name));
      }
    } catch {
      if (result.isConnected && modal.open && input.files[0] === file) {
        result.innerHTML = '<p class="error-text">Cannot read this file. Choose a FLUVI metrics CSV or JSON file.</p>';
      }
    }
  }
});

