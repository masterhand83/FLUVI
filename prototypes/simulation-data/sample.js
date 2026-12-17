const icons = {
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  car: '<path d="M5 16v2m14-2v2M4 16v-5l2-5h12l2 5v5H4zm0-5h16M7 13h1m8 0h1"/>',
  demand: '<path d="M5 18v-4m7 4V9m7 9V5"/>',
  next: '<path d="M4 12h13m-5-5 5 5-5 5m7-10v10"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v6m0-10h.01"/>',
  play: '<path d="m8 5 12 7-12 7z"/>',
  pause: '<path d="M9 5v14m6-14v14"/>',
};

function icon(name) {
  return `<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[name]}</svg>`;
}

const initialClock = 17 * 3600 + 29 * 60 + 56;
const changeClock = 21 * 3600;
const startTicks = 18898;
const sample = document.querySelector('#sample');
const playback = document.querySelector('#playback');
const step = document.querySelector('#step');
let playing = false;
let ticks = 0;

function durationText(minutes) {
  if (minutes < 60) return `In ${minutes} sim min`;
  return `In ${Math.floor(minutes / 60)} h ${minutes % 60} min (sim time)`;
}

function currentReadings() {
  const startingAt = sample.value === 'transition' ? changeClock - 6 : initialClock;
  const seconds = startingAt + ticks * 2;
  const beforeChange = seconds < changeClock;
  const clock = new Date(seconds * 1000).toISOString().slice(11, 19);
  const vehicles = (1239 + Math.round(9 * Math.sin(ticks / 40))).toLocaleString('en');
  const minutes = Math.max(0, Math.ceil((changeClock - seconds) / 60));
  return {
    clock, vehicles,
    demand: beforeChange ? '1.10×' : '0.40×',
    relative: beforeChange ? '10% above baseline' : '60% below baseline',
    countdown: beforeChange ? durationText(minutes) : 'Change applied',
    forecast: '21:00 · 0.40×',
    nextHeading: beforeChange ? 'Next demand change' : 'Latest demand change',
    scheduleHeading: beforeChange ? 'Next · Monday 21:00' : 'Applied · Monday 21:00',
    forecastSentence: beforeChange ? 'At 21:00, demand drops to 60% below baseline.' : 'The 21:00 change is in effect.',
    steps: (startTicks + ticks).toLocaleString('en'),
    fps: playing ? '8.5 frames/s (sample)' : 'Paused',
  };
}

function reading(key) {
  return `<span data-reading="${key}">${currentReadings()[key]}</span>`;
}

function updateReadings() {
  const readings = currentReadings();
  document.querySelectorAll('[data-reading]').forEach(element => {
    const value = readings[element.dataset.reading];
    if (element.textContent !== value) element.textContent = value;
  });
}

function metric(symbol, label, value, extra = '') {
  return `<div class="metric">${icon(symbol)}<div><span class="metric-label">${label}</span><strong>${value}</strong>${extra}</div></div>`;
}

function diagnostics() {
  return `<dl class="diagnostics">
    <div><dt>Simulation steps</dt><dd>${reading('steps')}</dd></div>
    <div><dt>Frame rate</dt><dd>${reading('fps')}</dd></div>
    <div><dt>Graphics</dt><dd>AMD Radeon Graphics (RADV RENOIR) · Vulkan</dd></div>
  </dl>`;
}

function technicalDetails() {
  return `<details class="technical">
    <summary>${icon('info')} <span>Technical details</span> ${icon('down')}</summary>
    ${diagnostics()}
  </details>`;
}

const demandExplanation = 'Traffic demand sets how many new vehicles try to enter. 1× is the baseline.';

function setPlaying(value) {
  playing = value;
  playback.innerHTML = `${icon(playing ? 'pause' : 'play')} ${playing ? 'Pause' : 'Play'}`;
  step.disabled = playing;
  updateReadings();
}

function resetSample() {
  ticks = 0;
  setPlaying(false);
}

playback.addEventListener('click', () => setPlaying(!playing));
step.addEventListener('click', () => {
  ticks += 1;
  updateReadings();
});
document.querySelector('#reset').addEventListener('click', resetSample);
sample.addEventListener('change', resetSample);
setInterval(() => {
  if (!playing || document.hidden) return;
  ticks += 1;
  updateReadings();
}, 100);
setPlaying(false);
