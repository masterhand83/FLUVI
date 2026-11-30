export async function waitForDesktopReady(page, origin) {
	// "hidden" also matches an element that is not in the DOM yet. Electron's
	// firstWindow can be the initial blank page, before loadURL has completed.
	await page.waitForURL(`${origin}/`, { waitUntil: "load", timeout: 60000 })
	await page.locator("#loadingScreen").waitFor({ state: "hidden", timeout: 60000 })
}
