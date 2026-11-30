import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { dirname, join } from "node:path"
import test from "node:test"
import { fileURLToPath } from "node:url"

const root = fileURLToPath(new URL("../../../", import.meta.url))
const resources = [
	"apps/v1/src/locales/catalogs.js",
	"apps/v1/src/python/analizador-mensajes.json",
	"apps/v1/src/libs/i18next/i18next.min.js",
]

test("Windows-style Git checkout stages fresh, unchanged desktop resources", async () => {
	const parent = await mkdtemp(join(tmpdir(), "fluvi-checkout-"))
	const repository = join(parent, "repository")
	const checkout = join(parent, "checkout")
	const payload = join(parent, "payload")
	const env = {
		...process.env,
		GIT_CONFIG_NOSYSTEM: "1",
		GIT_CONFIG_GLOBAL: process.platform === "win32" ? "NUL" : "/dev/null",
	}
	const git = (...args) => execFileSync("git", ["-C", repository, ...args], { env })
	const stage = () => execFileSync(process.execPath, [
		"--input-type=module", "-e",
		'const {pathToFileURL}=await import("node:url"); const {stagePayload}=await import(pathToFileURL(process.argv[2])); await stagePayload(process.argv[3]);',
		"payload-check", join(checkout, "apps/desktop/scripts/stage-payload.mjs"), payload,
	], { env, stdio: "pipe" })
	try {
		await mkdir(repository)
		for (const path of [
			"apps/desktop/scripts/stage-payload.mjs",
			"apps/v1/scripts/build-static.mjs",
			"apps/v1/scripts/build-locales.mjs",
			"apps/v1/index.html",
			"apps/v1/src/locales/es/translation.json",
			"apps/v1/src/locales/en/translation.json",
			...resources,
		]) {
			await mkdir(dirname(join(repository, path)), { recursive: true })
			await copyFile(join(root, path), join(repository, path))
		}
		try {
			await copyFile(join(root, ".gitattributes"), join(repository, ".gitattributes"))
		} catch (error) {
			if (error.code !== "ENOENT") throw error
		}
		await mkdir(join(repository, "apps/v1/assets"))
		await writeFile(join(repository, "apps/v1/assets/example.txt"), "fixture\n")
		git("-c", "init.defaultBranch=main", "init")
		git("-c", "core.autocrlf=false", "add", "--all")
		git("-c", "core.autocrlf=true", "checkout-index", "--all",
			`--prefix=${checkout.replaceAll("\\", "/")}/`)

		// Confirm the fixture really uses Windows conversion for ordinary text.
		assert.ok((await readFile(join(checkout, "apps/v1/index.html"))).includes(Buffer.from("\r\n")))
		stage()
		for (const resource of resources) {
			assert.deepEqual(
				await readFile(join(payload, resource.replace("apps/v1/", ""))),
				await readFile(join(root, resource)),
				resource,
			)
		}
		assert.deepEqual(await readFile(join(payload, "index.html")),
			await readFile(join(checkout, "apps/v1/index.html")))

		// Truly stale generated files must still fail, not be silently rebuilt.
		for (const [path, message] of [
			[resources[0], /catalogs\.js is out of date/],
			[resources[1], /analizador-mensajes\.json is out of date/],
		]) {
			const file = join(checkout, path)
			const original = await readFile(file)
			await writeFile(file, "stale generated content\n")
			assert.throws(stage, message)
			await writeFile(file, original)
		}
	} finally {
		await rm(parent, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 })
	}
})
