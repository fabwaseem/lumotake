// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Starts the real app for tests: generated sources, its own data folder, and a debugging port.
// Usage: node tools/rig.mjs [data folder name] [--keep]
import { spawn } from "node:child_process";
import { mkdirSync, rmSync } from "node:fs";
import { resolve } from "node:path";

const name = process.argv[2] ?? "e2e";
if (!/^[a-z0-9-]+$/.test(name)) throw new Error("The data folder name may only use letters, digits and dashes.");
const root = resolve(import.meta.dirname, "..");
const data = resolve(root, ".fixtures", name);
if (!process.argv.includes("--keep")) rmSync(data, { recursive: true, force: true });
mkdirSync(data, { recursive: true });

const child = spawn("pnpm", ["tauri", "dev", "--no-watch"], {
	cwd: root,
	shell: true,
	stdio: "inherit",
	env: {
		...process.env,
		LUMOTAKE_TEST_RIG: "1",
		LUMOTAKE_DATA_DIR: data,
		WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9331",
		WEBVIEW2_USER_DATA_FOLDER: resolve(root, ".fixtures", "webview"),
	},
});
child.on("exit", (code) => process.exit(code ?? 0));
