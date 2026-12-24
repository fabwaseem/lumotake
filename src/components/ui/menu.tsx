// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Menu as M } from "@base-ui/react/menu";
import { Fragment, type ReactElement } from "react";
import { Icon, type IconName } from "./icons";

export type MenuEntry =
	{ label: string; icon?: IconName; keys?: string; on?: boolean; off?: boolean; run: () => void } | "line" | { heading: string };

export function DropMenu({
	trigger,
	items,
	align = "end",
}: {
	trigger: ReactElement;
	items: MenuEntry[];
	align?: "start" | "end";
}) {
	return (
		<M.Root>
			<M.Trigger render={trigger} />
			<M.Portal>
				<M.Positioner sideOffset={4} align={align} className="z-50">
					<M.Popup className="pop max-h-[min(420px,var(--available-height))] max-w-80 min-w-48 overflow-y-auto p-1">
						{items.map((i, n) =>
							i === "line" ? (
								// biome-ignore lint/suspicious/noArrayIndexKey: separators have no identity
								<M.Separator key={n} className="mx-2 my-1 h-px bg-line" />
							) : "heading" in i ? (
								<div key={i.heading} className="px-2.5 pt-1.5 pb-1 text-label text-ink3">
									{i.heading}
								</div>
							) : (
								<Fragment key={i.label}>
									<M.Item disabled={i.off} onClick={i.run} className="item">
										{i.icon && <Icon name={i.icon} size={14} className="shrink-0 text-ink2" />}
										<span className="min-w-0 flex-1 truncate">{i.label}</span>
										{i.on && <Icon name="check" size={13} />}
										{i.keys && <span className="kbd">{i.keys}</span>}
									</M.Item>
								</Fragment>
							),
						)}
					</M.Popup>
				</M.Positioner>
			</M.Portal>
		</M.Root>
	);
}
