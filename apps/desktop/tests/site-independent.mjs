// Explicit Linux integration check. CDN access is allowed; hosted pages are not.
import assert from "node:assert/strict"
import { mkdtemp, readFile, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { _electron as electron } from "playwright-core"
import electronPath from "electron"
import { DESKTOP_PORT } from "../server.mjs"

if (process.platform !== "linux") {
	throw new Error("Run this isolated integration check on Linux. Use native artifact acceptance on Windows and macOS.")
}

const home = await mkdtemp(join(tmpdir(), "fluvi-site-independent-"))
const origin = `http://127.0.0.1:${DESKTOP_PORT}`
const cdnHosts = new Set(["cdn.jsdelivr.net", "cdnjs.cloudflare.com"])
const blocked = []
const remoteFailures = []
let desktop

try {
	desktop = await electron.launch({
		executablePath: process.argv[2] ?? electronPath,
		args: process.argv[2] ? [] : [fileURLToPath(new URL("../", import.meta.url))],
		env: { ...process.env, XDG_CONFIG_HOME: home },
	})
	const page = await desktop.firstWindow()
	await page.waitForURL(`${origin}/`)
	// Install interception before a cache-free reload. Routing disables Chromium's
	// HTTP cache, so the initial launch cannot hide a hosted-site dependency.
	await page.context().route("**/*", async (route) => {
		const url = new URL(route.request().url())
		if (!["http:", "https:"].includes(url.protocol) || url.origin === origin || cdnHosts.has(url.hostname)) {
			await route.continue()
		} else {
			blocked.push(url.href)
			await route.abort("internetdisconnected")
		}
	})
	page.on("response", (response) => {
		if (cdnHosts.has(new URL(response.url()).hostname) && !response.ok()) {
			remoteFailures.push(`${response.status()} ${response.url()}`)
		}
	})
	await desktop.evaluate(async ({ session }) => session.defaultSession.clearCache())
	await page.reload()
	await page.locator("#loadingScreen").waitFor({ state: "hidden", timeout: 60000 })
	assert.equal(await page.evaluate(() => window.calles.length > 0), true, "bundled campus map")
	assert.deepEqual(await page.evaluate(() => [
		typeof window.PIXI?.Application, typeof window.JSZip, typeof window.loadPyodide,
	]), ["function", "function", "function"], "real CDN libraries")

	// Prove the deny rule works, rather than assuming a lack of requests proves it.
	assert.equal(await page.evaluate(async () => {
		try {
			await fetch("https://fluvi.netlify.app/")
			return false
		} catch {
			return true
		}
	}), true)
	assert.deepEqual(blocked.splice(0), ["https://fluvi.netlify.app/"])

	const map = {
		version: "1.0",
		nombre: "Desktop independence",
		calles: [{
			nombre: "Independent road", tipo: "generador", tamano: 12, carriles: 1,
			x: 30, y: 40, angulo: 0, probabilidadGeneracion: 1,
			probabilidadSaltoDeCarril: 0, vertices: [],
		}],
		conexiones: [],
		edificios: [],
	}
	// Approve only the map import confirmation; no native dialogs are tested here.
	await page.evaluate(() => { window.confirm = () => true })
	await page.locator("#inputCargarSimulacion").setInputFiles({
		name: "independent-map.json",
		mimeType: "application/json",
		buffer: Buffer.from(JSON.stringify(map)),
	})
	await page.waitForFunction(() => window.calles.length === 1 && window.calles[0].nombre === "Independent road")
	assert.deepEqual(await page.evaluate(() => ({
		cells: window.calles[0].tamano,
		lanes: window.calles[0].carriles,
		x: window.calles[0].x,
		y: window.calles[0].y,
	})), { cells: 12, lanes: 1, x: 30, y: 40 })
	assert.equal(await page.locator("#btnPaso").isEnabled(), true)
	const exports = await page.evaluate(async () => {
		const before = window.tiempoToJSON()
		for (let i = 0; i < 10; i++) document.getElementById("btnPaso").click()
		const after = window.tiempoToJSON()
		// Capture the real save payload without opening the OS Save As dialog.
		const originalURL = URL.createObjectURL
		const originalClick = HTMLAnchorElement.prototype.click
		const originalPrompt = window.prompt
		let saved
		try {
			URL.createObjectURL = (blob) => { saved = blob; return originalURL(blob) }
			HTMLAnchorElement.prototype.click = () => {}
			window.prompt = () => "Desktop independence"
			window.guardarSimulacion()
		} finally {
			URL.createObjectURL = originalURL
			HTMLAnchorElement.prototype.click = originalClick
			window.prompt = originalPrompt
		}
		const canvas = window.mapScreenshot.capture()
		const image = canvas.toDataURL("image/png")
		const csv = construirMetricasCSV().content
		const json = JSON.parse(construirMetricasJSON().content)
		const zip = new JSZip()
		zip.file("map.json", await saved.text())
		zip.file("metrics.csv", csv)
		zip.file("map.png", image.split(",")[1], { base64: true })
		const archive = await JSZip.loadAsync(await zip.generateAsync({ type: "uint8array" }))
		return {
			before, after, map: JSON.parse(await archive.file("map.json").async("string")),
			csv: await archive.file("metrics.csv").async("string"),
			points: json.metadata.totalDataPoints,
			png: Array.from((await archive.file("map.png").async("uint8array")).slice(0, 8)),
			width: canvas.width, height: canvas.height,
		}
	})
	assert.notDeepEqual(exports.after, exports.before, "manual steps advance the virtual clock")
	assert.equal(exports.map.nombre, "Desktop independence")
	assert.equal(exports.map.calles.length, 1)
	assert.equal(exports.map.calles[0].nombre, "Independent road")
	assert.equal(exports.map.calles[0].tamano, 12)
	assert.match(exports.csv, /Marca de Tiempo,Densidad/)
	assert.ok(exports.points > 0, "simulation metrics")
	assert.deepEqual(exports.png, [137, 80, 78, 71, 13, 10, 26, 10])
	assert.ok(exports.width > 0 && exports.height > 0, "map image dimensions")
	console.log("PASS: bundled startup, map import/save, simulation, metrics, PNG and real JSZip with hosted sites blocked")

	// Use a fixed input and the real Pyodide runtime, not an analyzer mock.
	const csv = await readFile(new URL("../../v1/tests/fixtures/legacy-metrics.csv", import.meta.url), "utf8")
	const analysis = await page.evaluate(async (content) => {
		const result = await window.analizarMetricasParaExportacion(content, "csv")
		return {
			statistics: Boolean(result.estadisticas),
			images: Object.fromEntries(await Promise.all(
				Object.entries(result.imagenes).map(async ([key, image]) => {
					const blob = await (await fetch(image)).blob()
					return [key, Array.from(new Uint8Array(await blob.arrayBuffer()).slice(0, 8))]
				}),
			)),
		}
	}, csv)
	assert.equal(analysis.statistics, true)
	assert.deepEqual(Object.keys(analysis.images).sort(), ["distribuciones", "fundamentales", "temporal"])
	for (const signature of Object.values(analysis.images)) {
		assert.deepEqual(signature, [137, 80, 78, 71, 13, 10, 26, 10])
	}
	assert.deepEqual(blocked, [], "no application requests to hosted sites or undeclared remote hosts")
	assert.deepEqual(remoteFailures, [], "CDN responses")
	console.log("PASS: real network Python analysis produces all three PNGs without the hosted site")
	await Promise.all([desktop.waitForEvent("close"), page.close()])
	desktop = undefined
	await assert.rejects(fetch(origin))
} finally {
	await desktop?.close()
	await rm(home, { recursive: true, force: true })
}
