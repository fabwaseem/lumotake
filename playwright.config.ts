// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { defineConfig } from "@playwright/test";

// One real app at a time: every spec starts its own copy on the same debugging port.
export default defineConfig({
	testDir: "e2e",
	workers: 1,
	timeout: 90_000,
	expect: { timeout: 8_000 },
	reporter: [["list"]],
	outputDir: ".fixtures/test-results",
	webServer: { command: "pnpm dev", url: "http://localhost:1431", reuseExistingServer: true },
});
