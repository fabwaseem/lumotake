// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Checks that every hand-written source file names its licence and copyright holder.
//   node tools/headers.mjs
import { readdirSync, readFileSync } from "node:fs";
import { extname, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const skip = new Set(["node_modules", "target", "dist", "release", "gen"]);
const kinds = new Set([".rs", ".ts", ".tsx", ".mjs", ".js", ".css", ".hlsl", ".py", ".sh", ".ps1"]);
const missing = [];
const walk = (dir) => {
	for (const e of readdirSync(dir, { withFileTypes: true })) {
		const path = `${dir}/${e.name}`;
		if (e.isDirectory()) {
			if (!skip.has(e.name) && (!e.name.startsWith(".") || e.name === ".github")) walk(path);
		} else if (kinds.has(extname(e.name))) {
			const head = readFileSync(path, "utf8").slice(0, 300);
			if (!head.includes("SPDX-License-Identifier: AGPL-3.0-only") || !head.includes("Copyright (C) 2026 Waseem Anjum"))
				missing.push(path);
		}
	}
};
walk(root);
console.log(missing.length ? `No header in:\n${missing.join("\n")}` : "Every source file has its header.");
process.exit(missing.length ? 1 : 0);
