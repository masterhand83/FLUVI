import { createServer } from 'node:http'
import { afterAll, beforeAll, expect, test } from 'vitest'
import { openSimulator } from './helpers/simulator.mjs'

const simulators = []
const imageServer = createServer((_, response) => {
    response.writeHead(200, { 'Content-Type': 'image/svg+xml', 'Access-Control-Allow-Origin': '*' })
    response.end('<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="red"/></svg>')
})

beforeAll(async () => {
    await new Promise(resolve => imageServer.listen(0, '127.0.0.1', resolve))
    simulators.push(await openSimulator({ usePixi: false }))
    const pixiSimulator = await openSimulator({ usePixi: true, browserArgs: ['--enable-unsafe-swiftshader'] })
    simulators.push(pixiSimulator)
    await pixiSimulator.page.waitForFunction(() => pixiInitialized, { polling: 100 })
}, 120000)

afterAll(async () => {
    for (const simulator of simulators) await simulator?.close()
    await new Promise(resolve => imageServer.close(resolve))
})

async function exportCompleteZip(page, referenceUrl) {
    return page.evaluate(async url => {
        clearMetricHistories()
        for (let i = 0; i < 10; i++) document.getElementById('btnPaso').click()
        updateMetricsHistory(calculateMetrics())
        updateCharts()

        const sample = document.createElement('canvas')
        sample.width = 2
        sample.height = 2
        const sampleContext = sample.getContext('2d')
        sampleContext.fillStyle = '#ff0000'
        sampleContext.fillRect(0, 0, 2, 2)
        const image = sample.toDataURL('image/png')
        await window.setReferenceImage(url ? { url } : image)
        if (!window.referenceImage?.image) return { error: 'Reference image did not load' }
        Object.assign(window.referenceImage, { x: 3000, y: -1000, width: 300, height: 200, opacity: 0.5 })
        Object.assign(window.configuracionTiempo, { horaActual: 12, minutoActual: 0, segundoActual: 0 })
        window.mapBackgroundCycle.setBackgroundPreset('custom', '#204080')
        window.renderizarCanvas()
        const camera = window.pixiApp?.cameraController
        const visibleCanvas = document.getElementById('simuladorCanvas')
        const referenceIsOffscreen = 3000 * (camera?.scale ?? window.escala) +
            (camera?.offsetX ?? window.offsetX) > visibleCanvas.clientWidth
        window.analizarMetricasParaExportacion = async () => ({
            estadisticas: { columns: ['index', 'Densidad'], rows: [['mean', 1]] },
            capacidad: { capacidad_maxima: 1 },
            imagenes: { temporal: image, fundamentales: image, distribuciones: image },
        })

        const originalCreate = URL.createObjectURL
        let exported
        URL.createObjectURL = blob => { exported = blob; return originalCreate(blob) }
        document.getElementById('btnExportarTodo').click()
        while (document.getElementById('btnExportarTodo').disabled) {
            await new Promise(resolve => setTimeout(resolve, 20))
        }
        URL.createObjectURL = originalCreate
        if (!exported) return { error: 'No ZIP produced' }

        const zip = await JSZip.loadAsync(exported)
        const names = Object.keys(zip.files).sort()
        const csv = await zip.file('metricas.csv').async('string')
        const json = JSON.parse(await zip.file('metricas.json').async('string'))
        const python = JSON.parse(await zip.file('analisis_metricas.json').async('string'))
        const map = await zip.file('mapa_actual.png').async('blob')
        const bitmap = await createImageBitmap(map)
        const pixels = document.createElement('canvas')
        pixels.width = bitmap.width
        pixels.height = bitmap.height
        const context = pixels.getContext('2d')
        context.drawImage(bitmap, 0, 0)
        const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height)
        const background = [...data.slice(0, 4)]
        let referencePixels = 0
        for (let i = 0; i < data.length; i += 4) {
            if (Math.abs(data[i] - 144) <= 1 && Math.abs(data[i + 1] - 32) <= 1 &&
                Math.abs(data[i + 2] - 64) <= 1 && data[i + 3] === 255) referencePixels++
        }
        bitmap.close()
        return {
            names,
            csvHasHeader: csv.includes('Marca de Tiempo,Densidad'),
            jsonPoints: json.metadata.totalDataPoints,
            pythonKeys: Object.keys(python.analysis).sort(),
            map: { background, referencePixels, referenceIsOffscreen },
            label: document.getElementById('btnExportarTodo').textContent.trim(),
            disabled: document.getElementById('btnExportarTodo').disabled,
        }
    }, referenceUrl)
}

test.each([
    ['Canvas 2D', 0],
    ['PixiJS', 1],
])('exports the complete ZIP from the %s renderer', async (_, index) => {
    const simulator = simulators[index]
    const referenceUrl = index === 1 ? `http://127.0.0.1:${imageServer.address().port}/reference.svg` : null
    const result = await exportCompleteZip(simulator.page, referenceUrl)
    expect(result.error, simulator.consoleErrors.join('\n')).toBeUndefined()
    expect(result.names).toEqual(expect.arrayContaining([
        'analisis_metricas.json',
        'analisis_temporal.png',
        'diagrama_fundamental.png',
        'distribuciones_correlaciones.png',
        'graficas/densidad.png',
        'graficas/entropia.png',
        'graficas/flujo_vehicular.png',
        'graficas/tasa_de_cambio.png',
        'graficas/velocidad.png',
        'mapa_actual.png',
        'mapa_de_calor.png',
        'metricas.csv',
        'metricas.json',
        'resumen.png',
    ]))
    expect(result.csvHasHeader).toBe(true)
    expect(result.jsonPoints).toBeGreaterThan(0)
    expect(result.pythonKeys).toEqual(['capacidad', 'estadisticas'])
    expect(result.map.referenceIsOffscreen).toBe(true)
    expect.soft(result.map.background).toEqual([32, 64, 128, 255])
    expect.soft(result.map.referencePixels).toBeGreaterThan(100)
    expect(result.label).toBe('Exportar todo (ZIP)')
    expect(result.disabled).toBe(false)
}, 60000)
