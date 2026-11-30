// Hold startup at explicit network boundaries, not with timing-dependent sleeps.
import assert from "node:assert/strict"
import { mkdtemp, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { _electron as electron } from "playwright-core"
import electronPath from "electron"
import { DESKTOP_PORT } from "../server.mjs"
import { waitForDesktopReady } from "./helpers/desktop-ready.mjs"

if (process.platform !== "linux") {
	throw new Error("This isolated startup check uses XDG_CONFIG_HOME on Linux; use native artifact acceptance on other platforms.")
}

const home = await mkdtemp(join(tmpdir(), "fluvi-startup-readiness-"))
const origin = `http://127.0.0.1:${DESKTOP_PORT}`
let desktop
let releaseDocument
let releaseScript
try {
	desktop = await electron.launch({
		executablePath: process.argv[2] ?? electronPath,
		args: process.argv[2] ? [] : [fileURLToPath(new URL("../", import.meta.url))],
		env: { ...process.env, XDG_CONFIG_HOME: home },
	})
	const page = await desktop.firstWindow()
	await page.waitForURL(`${origin}/`)
	await page.evaluate(() => localStorage.setItem("fluvi.interfaceLanguage", "en"))
	await desktop.evaluate(async ({ BrowserWindow }) => {
		await BrowserWindow.getAllWindows()[0].loadURL("about:blank")
	})
	const documentGate = new Promise((resolve) => { releaseDocument = resolve })
	const scriptGate = new Promise((resolve) => { releaseScript = resolve })
	await page.context().route(`${origin}/`, async (route) => {
		await documentGate
		await route.continue()
	})
	await page.context().route("**/pixi.min.js", async (route) => {
		await scriptGate
		await route.continue()
	})
	let ready = false
	const readiness = waitForDesktopReady(page, origin).then(() => { ready = true })
	// A round trip lets the readiness check inspect the initial blank window.
	await page.evaluate(() => document.readyState)
	await page.evaluate(() => document.readyState)
	const readyInBlankWindow = ready
	const navigation = page.goto(`${origin}/`, { waitUntil: "commit" })
	releaseDocument()
	await navigation
	await page.locator("#languagePreference").waitFor({ state: "attached" })
	const duringStartup = await page.evaluate(() => ({
		stored: localStorage.getItem("fluvi.interfaceLanguage"),
		active: window.fluviI18n.activeLanguage,
		selected: document.getElementById("languagePreference").value,
		readyState: document.readyState,
	}))
	assert.deepEqual(duringStartup, { stored: "en", active: "en", selected: "es", readyState: "loading" })
	assert.equal(readyInBlankWindow, false,
		`a blank window is not ready; the later startup state is ${JSON.stringify(duringStartup)}`)
	assert.equal(ready, false, "the static Spanish selector is not the initialized language preference")
	releaseScript()
	await readiness
	assert.equal(await page.locator("#languagePreference").inputValue(), "en")
	assert.equal(await page.evaluate(() => localStorage.getItem("fluvi.interfaceLanguage")), "en")
	console.log("PASS: startup waits for initialization; a saved English preference survives slow script loading")
} finally {
	releaseDocument?.()
	releaseScript?.()
	await desktop?.close()
	await rm(home, { recursive: true, force: true })
}
