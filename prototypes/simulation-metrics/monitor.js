const compactNames = ['Occupancy', 'Count change', 'Moving', 'Flow', 'Variety'];
const chartScales = [[0, 30], [-3, 3], [0, 100], [0, 2.5], [0, 1.6]];
const plotLeft = 30;
const plotRight = 248;

function monitor(title, view, contents) {
  return `<article class="monitor ${view}">
    <header class="monitor-header">
      <div class="row between">
        <span class="sample-status"><span aria-hidden="true" class="live-dot"></span> <span data-playback-status></span></span>
        ${action('playback', playing ? 'Pause' : 'Resume', '', 'small muted-button')}
      </div>
      <div class="monitor-actions">
        ${action('roads', scopeText(), 'roads', 'small', 'aria-label="Choose roads for charts"')}
        ${action('about', '', 'info', 'small', 'aria-label="What the measurements mean"')}
      </div>
      <p class="eyebrow monitor-label">${title}</p>
    </header>
    <div class="monitor-content">${contents}</div>
    <footer class="monitor-footer hint">
      <span data-window-start></span><span>Simulation time · 50 samples</span><span data-window-end></span>
    </footer>
    ${inlineTools()}
  </article>`;
}

function inlineTools() {
  return `<section class="metrics-tools" aria-labelledby="metrics-tools-title">
    <h2 id="metrics-tools-title" class="row">${icon('map')} Tools</h2>
    ${mapActions()}
    <details class="tools-exports"><summary>${icon('down')} Export metrics ${icon('chevron')}</summary>
      ${exportOptions()}</details>
    ${action('analyze', 'Analyze a saved file', 'file')}
  </section>`;
}

function metricCard(index) {
  const metric = metrics[index];
  const contents = `<span class="value-name">${icon(metric.key)} <span>${compactNames[index]}</span></span>
    <strong class="number" data-latest="${index}">—</strong>`;
  const title = `${metric.name}: ${metric.help}`;
  return `<button type="button" class="value-card" style="--metric:${metric.color}" data-action="metric" data-value="${index}"
    aria-pressed="${state.metric === index}" title="${title}">${contents}</button>`;
}

function monitorChart(index, sizing = '') {
  const metric = metrics[index];
  return `<figure class="monitor-chart ${sizing}" data-chart="${index}" style="--metric:${metric.color}">
    <figcaption>${metric.name}</figcaption>
    <div class="monitor-plot" role="img" aria-label="${metric.name} over the latest 50 samples"></div>
    <output class="point-label number" aria-hidden="true"></output>
  </figure>`;
}

function drawMonitorPlot(plot, values, index, marker) {
  if (!values.length) {
    plot.innerHTML = '<span class="no-samples">No roads selected</span>';
    return;
  }
  const [min, max] = chartScales[index];
  const top = 7;
  const bottom = 43;
  const x = i => plotLeft + i * (plotRight - plotLeft) / 49;
  const y = value => bottom - (value - min) * (bottom - top) / (max - min);
  const baseline = y(0);
  const coordinates = values.map((value, i) => `${x(i)},${y(value)}`).join(' ');
  plot.innerHTML = `<svg viewBox="0 0 252 50" preserveAspectRatio="none" aria-hidden="true">
    <path class="grid-line" d="M${plotLeft} ${top}H${plotRight}"/>
    <path class="zero-line" d="M${plotLeft} ${baseline}H${plotRight}"/>
    <polyline class="plot-trace" points="${coordinates}"/>
    <path class="sample-line" d="M${x(marker)} ${top}V${bottom}"/>
    <path class="sample-tick" d="M${x(marker)} ${y(values[marker]) - 2}v4"/>
  </svg>
  <span class="axis-max">${max}</span>
  <span class="axis-zero" style="--zero:${baseline * 2}%">0</span>
  ${min < 0 ? `<span class="axis-min">${min}</span>` : ''}`;
}

function refreshLive() {
  const start = head - 49;
  const rows = recording().slice(-50);
  const mostRecent = rows.at(-1);
  const selected = Math.max(start, Math.min(head, state.hover?.sample ?? head));
  const active = selected - start;
  stage.querySelectorAll('[data-latest]').forEach(node => {
    const index = Number(node.dataset.latest);
    node.textContent = formatted(metrics[index], mostRecent?.[index]);
  });
  stage.querySelectorAll('[data-chart]').forEach(figure => {
    const index = Number(figure.dataset.chart);
    const metric = metrics[index];
    const showSample = state.hover?.metric === index;
    drawMonitorPlot(figure.querySelector('.monitor-plot'), rows.map(row => row[index]), index, showSample ? active : 49);
    const label = figure.querySelector('.point-label');
    label.textContent = showSample && rows.length
      ? `${timestamp(selected)} · ${formatted(metric, rows[active][index])}` : '';
  });
  stage.querySelector('[data-window-start]').textContent = timestamp(start);
  stage.querySelector('[data-window-end]').textContent = timestamp(head);
  document.querySelector('.map-time').textContent = timestamp(head);
  updatePlayback(stage.querySelector('[data-action="playback"]'));
}

function updatePlayback(control) {
  if (!control) return;
  control.textContent = playing ? 'Pause' : 'Resume';
  const status = stage.querySelector('[data-playback-status]');
  status.textContent = playing ? 'Live sample' : 'Sample paused';
  status.parentElement.toggleAttribute('data-paused', !playing);
  document.querySelector('#run-state').textContent = playing ? 'Playing' : 'Paused';
}

document.addEventListener('pointermove', event => {
  const plot = event.target.closest('.monitor-plot');
  if (event.pointerType === 'touch') return;
  if (!plot) {
    if (state.hover) {
      state.hover = null;
      refreshLive();
    }
    return;
  }
  const bounds = plot.getBoundingClientRect();
  const x = (event.clientX - bounds.left) * 252 / bounds.width;
  const sample = head - 49 + Math.round(Math.max(0, Math.min(1, (x - plotLeft) / (plotRight - plotLeft))) * 49);
  const metric = Number(plot.parentElement.dataset.chart);
  if (state.hover?.metric === metric && state.hover.sample === sample) return;
  state.hover = { sample, metric };
  refreshLive();
});

window.addEventListener('blur', () => {
  if (state.hover) {
    state.hover = null;
    if (stage.querySelector('.monitor')) refreshLive();
  }
});

setInterval(() => {
  if (!playing || !stage.querySelector('.monitor')) return;
  head += 1;
  refreshLive();
  if (!state.picking) renderMap();
}, 1250);
