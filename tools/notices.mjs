// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Collects the licences of everything that ends up in the installer into one text file.
//   node tools/notices.mjs
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const tauri = resolve(root, "src-tauri");
const run = (cmd, args, cwd) => execFileSync(cmd, args, { cwd, encoding: "utf8", maxBuffer: 1 << 28, shell: cmd === "pnpm" });

const target = "x86_64-pc-windows-msvc";
// Only what is linked into the program: no build tools and no test helpers.
const linked = new Set(
	run("cargo", ["tree", "--offline", "-e", "normal", "--prefix", "none", "--target", target, "-f", "{p}"], tauri)
		.split("\n")
		.map((l) => l.trim().split(" ").slice(0, 2).join(" "))
		.filter(Boolean),
);
const meta = JSON.parse(run("cargo", ["metadata", "--offline", "--format-version", "1", "--filter-platform", target], tauri));
const items = meta.packages
	.filter((p) => linked.has(`${p.name} v${p.version}`) && p.name !== "lumotake")
	.map((p) => ({
		name: p.name,
		version: p.version,
		licence: p.license ?? "see text",
		url: p.repository,
		dir: dirname(p.manifest_path),
	}));
for (const [licence, list] of Object.entries(JSON.parse(run("pnpm", ["licenses", "list", "--prod", "--json"], root))))
	for (const p of list) items.push({ name: p.name, version: p.versions[0], licence, url: p.homepage, dir: p.paths[0] });
// Linked into the program by webview2-com-sys, which does not carry its licence.
items.push({
	name: "Microsoft WebView2 loader",
	version: "1.0.3650.58",
	licence: "BSD-3-Clause",
	url: "https://www.nuget.org/packages/Microsoft.Web.WebView2",
	dir: resolve(root, "tools/texts"),
	file: "webview2-loader.txt",
});

// Licences whose code may be part of a program under AGPL-3.0. A new one has to be looked at first.
const fits = new Set([
	"0BSD",
	"Apache-2.0",
	"BSD-2-Clause",
	"BSD-3-Clause",
	"CC0-1.0",
	"ISC",
	"MIT",
	"MIT-0",
	"MPL-2.0",
	"OFL-1.1",
	"Unicode-3.0",
	"Unlicense",
	"Zlib",
]);
const allowed = (text) =>
	text
		.replace(/[()]/g, "")
		.split(/ OR |\//)
		.some((one) => one.split(" AND ").every((l) => fits.has(l.trim())));
const conflicts = items.filter((p) => !allowed(p.licence));
if (conflicts.length) {
	console.error(`Check these licences before shipping:\n${conflicts.map((p) => `${p.name} ${p.licence}`).join("\n")}`);
	process.exit(1);
}
items.sort((a, b) => a.name.localeCompare(b.name));

const texts = new Map();
const without = [];
for (const p of items) {
	const files = p.file
		? [p.file]
		: existsSync(p.dir)
			? readdirSync(p.dir).filter(
					(f) =>
						/^(licen[cs]e|copying|copyright|notice|unlicense|ofl)/i.test(f) &&
						/^[^.]*(\.(txt|md))?$|-(mit|apache|zlib|bsd).*/i.test(f),
				)
			: [];
	let any = false;
	for (const f of files) {
		let t;
		try {
			t = readFileSync(resolve(p.dir, f), "utf8").replaceAll("\r\n", "\n").trim();
		} catch {
			continue;
		}
		any = true;
		if (!texts.has(t)) texts.set(t, []);
		texts.get(t).push(`${p.name} ${p.version}`);
	}
	if (!any) without.push(`${p.name} ${p.version} (${p.licence}) ${p.url ?? ""}`);
}
let out = `Lumotake itself is under the GNU AGPL 3.0, see LICENSE. It contains the open source software listed here. Each part stays under its own licence.\nParts under the Mozilla Public License 2.0 are used unchanged. Their source is at the address beside them.\n\n`;
for (const p of items) out += `${p.name} ${p.version}  ${p.licence}  ${p.url ?? ""}\n`;
if (without.length)
	out += `\nThese packages come without a licence file. Their declared licence applies:\n\n${without.join("\n")}\n`;
for (const [t, who] of texts) out += `\n${"=".repeat(78)}\n${[...new Set(who)].join(", ")}\n${"-".repeat(78)}\n\n${t}\n`;
writeFileSync(resolve(root, "THIRD-PARTY.txt"), out);
console.log(
	`${items.length} packages, ${texts.size} licence texts, ${without.length} without a file, ${Math.round(out.length / 1024)} KB`,
);
