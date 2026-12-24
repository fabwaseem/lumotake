// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import base from "../playwright.config";

export default { ...base, testDir: ".", testMatch: "shots.ts", outputDir: "../.fixtures/shots-results" };
