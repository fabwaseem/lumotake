// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Asks the public OSV database about known problems in the exact crate versions of Cargo.lock.
// Only names and versions of public crates are sent.  node tools/advisories.mjs
import { readFileSync } from "node:fs";

const lock = readFileSync(new URL("../src-tauri/Cargo.lock", import.meta.url), "utf8");
const crates = [...lock.matchAll(/name = "(.+)"\r?\nversion = "(.+)"\r?\nsource = "registry/g)].map((m) => ({
	name: m[1],
	version: m[2],
}));
const r = await fetch("https://api.osv.dev/v1/querybatch", {
	method: "POST",
	body: JSON.stringify({
		queries: crates.map((c) => ({ version: c.version, package: { name: c.name, ecosystem: "crates.io" } })),
	}),
});
if (!r.ok) throw new Error(`OSV answered ${r.status}`);
const { results } = await r.json();
let n = 0;
for (const [i, x] of results.entries())
	for (const v of x.vulns ?? []) {
		const d = await (await fetch(`https://api.osv.dev/v1/vulns/${v.id}`)).json();
		console.log(
			`${crates[i].name} ${crates[i].version}: ${v.id} ${d.summary ?? ""} ${JSON.stringify(d.affected?.[0]?.database_specific?.informational ?? "")}`,
		);
		n++;
	}
console.log(`${crates.length} crates checked, ${n} notes`);
