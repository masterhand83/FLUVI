const exportKeys = ['density', 'netGeneration', 'speed', 'throughput', 'entropy'];
const exportOrder = [0, 3, 1, 2, 4];
const spanishLabels = ['Densidad', 'Cambio neto', 'Velocidad estimada', 'Flujo vehicular', 'Entropía'];
const imageNames = ['densidad', 'tasa_de_cambio', 'velocidad', 'flujo_vehicular', 'entropia'];
const textEncoder = new TextEncoder();
let exportInProgress = false;

function csvContent(rows, end) {
  const header = 'Marca de Tiempo,Densidad (%),Flujo (veh/s),Generacion Neta (veh/s),Velocidad (% movimiento),Entropia (bits)';
  return ['FLUVI - Simulador de Trafico - Exportacion de Metricas',
    `Tiempo Virtual: Lunes ${timestamp(end)}`, `Total de Mediciones: ${rows.length}`, '', header,
    ...rows.map((row, index) => [`Lunes ${timestamp(end - rows.length + 1 + index)}`, ...exportOrder.map(i => row[i])].join(',')), ''].join('\n');
}

function jsonContent(rows, end) {
  return JSON.stringify({
    metadata: { simulationName: 'FLUVI · Campus loop prototype', totalDataPoints: rows.length },
    metrics: {
      timestamps: rows.map((_, i) => `Lunes ${timestamp(end - rows.length + 1 + i)}`),
      ...Object.fromEntries(exportKeys.map((key, index) => [key, rows.map(row => row[index])])),
    },
  }, null, 2);
}

function analyzerRows(text, name) {
  let rows;
  if (/\.json$/i.test(name)) {
    const { metrics: series } = JSON.parse(text);
    const timestamps = series?.timestamps;
    if (!Array.isArray(timestamps) || !exportKeys.every(key =>
      Array.isArray(series[key]) && series[key].length === timestamps.length)) throw new Error('Invalid JSON columns');
    rows = timestamps.map((_, i) => exportKeys.map(key => series[key][i]));
  } else {
    const lines = text.split(/\r?\n/);
    const header = lines.findIndex(line => line.startsWith('Marca de Tiempo,'));
    if (header < 0) throw new Error('Missing CSV header');
    rows = lines.slice(header + 1).map(line => line.split(',')).filter(fields => fields.length === 6 &&
      fields[0].match(/\d{2}:\d{2}:\d{2}/) && fields.slice(1).every(value => value.trim())).map(fields => {
      const values = fields.slice(1).map(Number);
      return metrics.map((_, index) => values[exportOrder.indexOf(index)]);
    });
  }
  return rows.filter(row => row.every(Number.isFinite));
}

function average(rows, index) {
  return rows.reduce((sum, row) => sum + row[index], 0) / rows.length;
}

function showAnalysis(rows) {
  const result = document.querySelector('#analysis-result');
  result.innerHTML = rows.length ? `<div class="card stack tight"><strong>${rows.length} samples · Average values</strong>
    ${metrics.map((metric, index) => `<p class="row between hint"><span>${metric.name}</span>
      <b class="number">${formatted(metric, average(rows, index))}</b></p>`).join('')}</div>`
    : '<p class="error-text">This file has no valid samples.</p>';
}

function downloadLink(content, filename, type) {
  const url = URL.createObjectURL(new Blob([content], { type }));
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  return link;
}

function saveDownload(content, filename, type) {
  const link = downloadLink(content, filename, type);
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 30000);
}

function offerArchive(entries, kind) {
  say('Sample archive ready. ');
  clearTimeout(clearNotice);
  const link = downloadLink(zip(entries), `campus-loop-${kind}.zip`, 'application/zip');
  link.textContent = kind === 'images' ? 'Download images ZIP' : 'Download complete ZIP';
  link.addEventListener('click', () => {
    setTimeout(() => {
      if (link.isConnected) say('Sample download started.');
    }, 1000);
  }, { once: true });
  notice.append(link);
}

async function exportDemo(kind, language = 'en') {
  const end = head;
  const rows = recording(end);
  if (!rows.length || exportInProgress) return;
  if (kind === 'csv') {
    saveDownload(csvContent(rows, end), 'campus-loop-metrics.csv', 'text/csv');
  } else if (kind === 'json') {
    saveDownload(jsonContent(rows.slice(-50), end), 'campus-loop-latest.json', 'application/json');
  } else {
    exportInProgress = true;
    if (modal.open) modal.close();
    say('Preparing sample images…');
    try {
      const entries = await imageEntries(rows, language, end);
      if (kind === 'complete') {
        entries.push(
          ['campus-loop-metrics.csv', textEncoder.encode(csvContent(rows, end))],
          ['campus-loop-history.json', textEncoder.encode(jsonContent(rows, end))],
          ['analysis.json', textEncoder.encode(JSON.stringify(Object.fromEntries(
            metrics.map((metric, index) => [metric.name, formatted(metric, average(rows, index))])), null, 2))],
          ['mapa.png', await pngMap(false)],
        );
      }
      offerArchive(entries, kind);
    } catch {
      say('Cannot prepare this download. Try again.');
      return;
    } finally {
      exportInProgress = false;
    }
    return;
  }
  say('Sample download started.');
}

async function png(width, height, draw) {
  const canvas = Object.assign(document.createElement('canvas'), { width, height });
  const context = canvas.getContext('2d');
  context.fillStyle = '#fff';
  context.fillRect(0, 0, width, height);
  draw(context);
  const blob = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'));
  return new Uint8Array(await blob.arrayBuffer());
}

function pngMap(heat) {
  const svg = mapDrawing({ heat }).replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" width="750" height="455" ')
    .replace('</svg>', `<style>
      .road-bed{stroke:#a5abbe;stroke-width:29}.road-fill{stroke:#222431;stroke-width:25}
      .lanes{stroke:#636779;stroke-dasharray:5 6}
      text{fill:#322b43;font:600 14px sans-serif}
    </style></svg>`);
  const image = new Image();
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  return image.decode().then(() => png(750, 455, context => {
    context.fillStyle = '#dcd6ea';
    context.fillRect(0, 0, 750, 455);
    context.drawImage(image, 0, 0);
  }));
}

async function imageEntries(rows, language, end) {
  const labels = language === 'es' ? spanishLabels : metrics.map(metric => metric.name);
  const series = metrics.map((metric, index) => png(750, 360, context => {
    const values = rows.map(row => row[index]);
    const low = Math.min(0, ...values);
    const high = Math.max(0, ...values);
    const padding = ((high - low) || 1) * .1;
    const y = value => 292 - ((value - low + padding) / (high - low + 2 * padding)) * 215;
    context.fillStyle = '#252233';
    context.font = 'bold 26px sans-serif';
    context.fillText(labels[index], 38, 43);
    context.font = '15px sans-serif';
    context.fillText('0', 35, y(0) + 5);
    context.fillText(timestamp(end - rows.length + 1), 58, 323);
    context.fillText(timestamp(end), 628, 323);
    context.fillText(formatted(metric, values.at(-1)), 590, 43);
    context.strokeStyle = '#9b8aa6';
    context.beginPath();
    context.moveTo(56, y(0));
    context.lineTo(700, y(0));
    context.stroke();
    context.strokeStyle = metric.color;
    context.lineWidth = 2.5;
    context.beginPath();
    values.forEach((value, i) => context.lineTo(56 + i * 644 / lastSample, y(value)));
    context.stroke();
  }).then(bytes => [`${imageNames[index]}.png`, bytes]));
  return Promise.all([
    ...series,
    png(750, 360, context => {
      context.fillStyle = '#252233';
      context.font = 'bold 27px sans-serif';
      context.fillText(language === 'es' ? 'Resumen · Campus loop' : 'Summary · Campus loop', 40, 52);
      context.font = '19px sans-serif';
      labels.forEach((label, index) => context.fillText(
        `${label}  ·  ${formatted(metrics[index], average(rows, index))}`, 40, 108 + 43 * index));
    }).then(bytes => ['resumen.png', bytes]),
    pngMap(true).then(bytes => ['mapa_de_calor.png', bytes]),
  ]);
}

// Uncompressed ZIP entries keep this prototype usable without a library or server.
function zip(entries) {
  const chunks = [];
  const directory = [];
  let offset = 0;
  let directorySize = 0;
  for (const [filename, data] of entries) {
    const name = textEncoder.encode(filename);
    let crc = -1;
    for (const byte of data) {
      crc ^= byte;
      for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
    }
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true);
    local.setUint32(14, ~crc, true);
    local.setUint32(18, data.length, true);
    local.setUint32(22, data.length, true);
    local.setUint16(26, name.length, true);
    chunks.push(local.buffer, name, data);
    const central = new DataView(new ArrayBuffer(46));
    central.setUint32(0, 0x02014b50, true);
    central.setUint16(4, 20, true);
    new Uint8Array(central.buffer).set(new Uint8Array(local.buffer, 4), 6);
    central.setUint32(42, offset, true);
    directory.push(central.buffer, name);
    offset += 30 + name.length + data.length;
    directorySize += 46 + name.length;
  }
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, entries.length, true);
  end.setUint16(10, entries.length, true);
  end.setUint32(12, directorySize, true);
  end.setUint32(16, offset, true);
  return new Blob([...chunks, ...directory, end.buffer]);
}
