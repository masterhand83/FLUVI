// Release check: start the real package outside the checkout, with its normal sandbox.
// CDP is test-only. Unlike Playwright's Electron launcher, no --no-sandbox is added.
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { mkdtemp, rm } from "node:fs/promises"
import { createServer } from "node:net"
import { tmpdir } from "node:os"
import { join, resolve } from "node:path"
import { setTimeout as delay } from "node:timers/promises"
import { chromium } from "playwright-core"
import { waitForDesktopReady } from "./helpers/desktop-ready.mjs"

const executable = resolve(process.argv[2])
const home = await mkdtemp(join(tmpdir(), "fluvi-release-"))
const socket = createServer()
await new Promise((done) => socket.listen(0, "127.0.0.1", done))
const port = socket.address().port
await new Promise((done) => socket.close(done))
const child = spawn(executable, [`--remote-debugging-port=${port}`], {
	cwd: home,
	env: { ...process.env, XDG_CONFIG_HOME: home, APPDATA: home, LOCALAPPDATA: home },
	stdio: "inherit",
})
let processError
child.on("error", (error) => { processError = error })
let closed = false
const processClosed = new Promise((done) => child.once("close", () => {
	closed = true
	done()
}))
async function waitForExit(timeout) {
	const controller = new AbortController()
	try {
		await Promise.race([
			processClosed,
			delay(timeout, undefined, { signal: controller.signal }).then(() => {
				throw new Error("packaged Electron did not finish shutdown")
			}),
		])
	} finally {
		controller.abort()
	}
}
let browser
try {
	for (let attempt = 0; attempt < 120; attempt++) {
		if (processError) throw processError
		try {
			browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`, { timeout: 1000 })
			break
		} catch {
			await delay(500)
		}
	}
	assert.ok(browser, "packaged Electron did not start with its normal sandbox")
	const context = browser.contexts()[0]
	const page = context.pages()[0] ?? await context.waitForEvent("page", { timeout: 30000 })
	await waitForDesktopReady(page, "http://127.0.0.1:47831")
	assert.equal(await page.evaluate(() => typeof require), "undefined")
	// Small runner displays use an overlay sidebar. Close it as a user would;
	// keep normal pointer checks on the transport controls below.
	if (!await page.locator("#sidebar").evaluate((sidebar) => sidebar.classList.contains("hidden"))) {
		await page.locator("#sidebarToggle").click()
	}
	await page.locator("#btnPauseResume").click()
	assert.equal(await page.locator("#btnPaso").isEnabled(), true)
	await page.locator("#btnPaso").click()
	await page.close()
	for (let attempt = 0; attempt < 40; attempt++) {
		try {
			await fetch("http://127.0.0.1:47831", { signal: AbortSignal.timeout(1000) })
		} catch {
			await waitForExit(15000)
			console.log("PASS: final v1 package startup, controls, isolation, and server shutdown")
			process.exitCode = 0
			break
		}
		await delay(250)
		if (attempt === 39) throw new Error("packaged app left its loopback server running")
	}
} finally {
	await browser?.close().catch(() => {})
	if (!closed) {
		child.kill()
		await waitForExit(10000)
	}
	await rm(home, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 })
}
