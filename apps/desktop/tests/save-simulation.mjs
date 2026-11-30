// Run against Electron itself: browser prompt mocks hide this desktop regression.
import assert from "node:assert/strict"
import { mkdtemp, readFile, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { _electron as electron } from "playwright-core"
import electronPath from "electron"
import { DESKTOP_PORT } from "../server.mjs"
import { waitForDesktopReady } from "./helpers/desktop-ready.mjs"

if (process.platform !== "linux") {
	throw new Error("This isolated save check uses XDG_CONFIG_HOME on Linux; use native artifact acceptance on other platforms.")
}

const home = await mkdtemp(join(tmpdir(), "fluvi-save-simulation-"))
let desktop
try {
	desktop = await electron.launch({
		executablePath: process.argv[2] ?? electronPath,
		args: process.argv[2] ? [] : [fileURLToPath(new URL("../", import.meta.url))],
		env: { ...process.env, XDG_CONFIG_HOME: home },
	})
	const page = await desktop.firstWindow()
	const errors = []
	page.on("pageerror", (error) => errors.push(error.message))
	await desktop.evaluate(({ app, BrowserWindow }) => {
		app.saveTestDownloads = []
		BrowserWindow.getAllWindows()[0].webContents.session.on("will-download", (_event, item) => {
			app.saveTestDownloads.push(item.getFilename())
		})
	})
	await waitForDesktopReady(page, `http://127.0.0.1:${DESKTOP_PORT}`)
	await page.locator('[data-bs-target="#collapseConstructor"]').click()
	await page.locator("#btnGuardarSimulacion").click()
	await page.evaluate(() => document.readyState)
	assert.deepEqual(errors, [], "Save simulation must not throw in Electron")
	await page.locator("#saveSimulationDialog").waitFor({ state: "visible" })
	// Cancel must not change the map or trigger a download.
	await page.locator('#saveSimulationDialog button[value="cancel"]').click()
	await page.locator("#saveSimulationDialog").waitFor({ state: "detached" })
	assert.deepEqual(await desktop.evaluate(({ app }) => app.saveTestDownloads), [])

	await page.locator("#btnGuardarSimulacion").click()
	await page.locator("#saveSimulationName").press("Escape")
	await page.locator("#saveSimulationDialog").waitFor({ state: "detached" })
	assert.deepEqual(await desktop.evaluate(({ app }) => app.saveTestDownloads), [])

	// Let the real download run, but give it a test path instead of an OS dialog.
	const destination = join(home, "saved-map.json")
	await desktop.evaluate(({ app, BrowserWindow }, path) => {
		app.saveTestDownload = new Promise((resolve) => {
			BrowserWindow.getAllWindows()[0].webContents.session.once("will-download", (_event, item) => {
				item.setSavePath(path)
				item.once("done", (_doneEvent, state) => resolve({ state, name: item.getFilename() }))
			})
		})
	}, destination)
	const expected = await page.evaluate(() => ({
		roads: window.calles.length,
		firstRoad: window.calles[0].nombre,
	}))
	await page.locator("#btnGuardarSimulacion").click()
	const defaultName = await page.locator("#saveSimulationName").inputValue()
	await page.locator("#saveSimulationName").fill("")
	await page.locator('#saveSimulationDialog button[value="save"]').click()
	assert.equal(await page.locator("#saveSimulationDialog").isVisible(), true, "empty name keeps the dialog open")
	assert.deepEqual(await desktop.evaluate(({ app }) => app.saveTestDownloads), [])
	assert.ok(defaultName.length > 0)
	await page.locator("#saveSimulationName").fill("Desktop save test")
	await page.locator('#saveSimulationDialog button[value="save"]').click()
	assert.deepEqual(errors, [])
	const download = await desktop.evaluate(({ app }) => app.saveTestDownload)
	assert.equal(download.state, "completed")
	assert.equal(download.name, "Desktop_save_test.json")
	const saved = JSON.parse(await readFile(destination, "utf8"))
	assert.equal(saved.nombre, "Desktop save test")
	assert.equal(saved.version, "1.0")
	assert.equal(saved.calles.length, expected.roads)
	assert.equal(saved.calles[0].nombre, expected.firstRoad)
	// A later save offers the last name; Enter saves instead of cancelling.
	await desktop.evaluate(({ app, BrowserWindow }, path) => {
		app.saveTestDownload = new Promise((resolve) => {
			BrowserWindow.getAllWindows()[0].webContents.session.once("will-download", (_event, item) => {
				item.setSavePath(path)
				item.once("done", (_doneEvent, state) => resolve(state))
			})
		})
	}, join(home, "keyboard-map.json"))
	await page.keyboard.press("ControlOrMeta+s")
	await page.keyboard.press("ControlOrMeta+s")
	assert.equal(await page.locator("#saveSimulationDialog").count(), 1, "one dialog for repeated save shortcuts")
	assert.equal(await page.locator("#saveSimulationName").inputValue(), "Desktop save test")
	await page.locator("#saveSimulationName").press("Enter")
	assert.equal(await desktop.evaluate(({ app }) => app.saveTestDownload), "completed")
	assert.equal(JSON.parse(await readFile(join(home, "keyboard-map.json"), "utf8")).nombre, "Desktop save test")
	assert.deepEqual(errors, [])
	console.log("PASS: actual Save button, name dialog, cancellation and real JSON download in Electron")
} finally {
	await desktop?.close()
	await rm(home, { recursive: true, force: true })
}
