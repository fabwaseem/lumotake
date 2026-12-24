// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import "./styles/tokens.css";
import { Tooltip } from "@base-ui/react/tooltip";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { player } from "./features/editor/player";
import { useEditor } from "./features/editor/store";
import { Hud } from "./features/overlay/Hud";
import { Region } from "./features/overlay/Region";
import { Shell } from "./features/shell/Shell";
import { useApp } from "./lib/app";

const view = new URLSearchParams(location.search).get("view");
if (view === "region") document.body.style.background = "transparent";
// The recording bar is always dark, like a camera's own display.
if (view === "hud") document.documentElement.dataset.theme = "dark";

if (import.meta.env.DEV) {
	// Lets the automated tests read exact state. Left out of release builds.
	Object.assign(window, { lumotake: { useApp, useEditor, player } });
}

const client = new QueryClient({ defaultOptions: { queries: { retry: false, networkMode: "always" } } });
const root = document.getElementById("root");
if (root) {
	createRoot(root).render(
		<StrictMode>
			<QueryClientProvider client={client}>
				<Tooltip.Provider delay={450}>{view === "hud" ? <Hud /> : view === "region" ? <Region /> : <Shell />}</Tooltip.Provider>
			</QueryClientProvider>
		</StrictMode>,
	);
}
