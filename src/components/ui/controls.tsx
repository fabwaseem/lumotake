// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { AlertDialog } from "@base-ui/react/alert-dialog";
import { Dialog } from "@base-ui/react/dialog";
import { Select as S } from "@base-ui/react/select";
import { Slider as Sl } from "@base-ui/react/slider";
import { Switch as Sw } from "@base-ui/react/switch";
import { Toggle } from "@base-ui/react/toggle";
import { ToggleGroup } from "@base-ui/react/toggle-group";
import { Tooltip } from "@base-ui/react/tooltip";
import { type ButtonHTMLAttributes, type ReactElement, type ReactNode, useId, useRef, useState } from "react";
import { Icon, type IconName } from "./icons";

type Look = "plain" | "raised" | "main";

export function Button({
	look = "raised",
	icon,
	busy,
	children,
	className = "",
	...p
}: ButtonHTMLAttributes<HTMLButtonElement> & { look?: Look; icon?: IconName; busy?: boolean }) {
	return (
		<button type="button" className={`ctl ctl-${look} ${className}`} aria-busy={busy} disabled={busy || p.disabled} {...p}>
			{icon && <Icon name={icon} />}
			{children}
		</button>
	);
}

export function Tip({ label, keys, children }: { label: string; keys?: string; children: ReactElement }) {
	return (
		<Tooltip.Root>
			<Tooltip.Trigger render={children} />
			<Tooltip.Portal>
				<Tooltip.Positioner sideOffset={6} className="z-50">
					<Tooltip.Popup className="pop flex items-center gap-2 px-2 py-1 text-label">
						{label}
						{keys && <span className="kbd">{keys}</span>}
					</Tooltip.Popup>
				</Tooltip.Positioner>
			</Tooltip.Portal>
		</Tooltip.Root>
	);
}

export function IconButton({
	icon,
	label,
	keys,
	look = "plain",
	className = "",
	...p
}: ButtonHTMLAttributes<HTMLButtonElement> & { icon: IconName; label: string; keys?: string; look?: Look }) {
	return (
		<Tip label={label} keys={keys}>
			<button type="button" aria-label={label} className={`ctl ctl-${look} w-7 px-0! ${className}`} {...p}>
				<Icon name={icon} />
			</button>
		</Tip>
	);
}

export function Switch({
	label,
	name,
	hint,
	checked,
	onChange,
	disabled,
}: {
	label: string;
	/** Spoken name when there is no visible label. */
	name?: string;
	hint?: string;
	checked: boolean;
	onChange: (v: boolean) => void;
	disabled?: boolean;
}) {
	const id = useId();
	return (
		<div className="flex min-h-7 items-center justify-between gap-3">
			<label htmlFor={id} className={disabled ? "text-ink3" : ""}>
				{label}
				{hint && <span className="block text-label text-ink3">{hint}</span>}
			</label>
			<Sw.Root
				id={id}
				aria-label={name}
				checked={checked}
				onCheckedChange={onChange}
				disabled={disabled}
				className="relative flex h-[18px] w-8 shrink-0 items-center rounded-full bg-raised-hi shadow-[inset_0_0_0_1px_var(--line)] transition-colors duration-[120ms] data-[checked]:bg-ink data-[disabled]:opacity-40"
			>
				<Sw.Thumb className="block size-3 translate-x-[3px] rounded-full bg-ink3 transition-transform duration-[120ms] data-[checked]:translate-x-[17px] data-[checked]:bg-on-ink" />
			</Sw.Root>
		</div>
	);
}

export function Slider({
	label,
	value,
	min = 0,
	max = 1,
	step = 0.01,
	reset,
	format = (v) => `${Math.round(v * 100)}%`,
	onChange,
	disabled,
}: {
	label: string;
	value: number;
	min?: number;
	max?: number;
	step?: number;
	/** Double-click goes back here. */
	reset?: number;
	format?: (v: number) => string;
	onChange: (v: number) => void;
	disabled?: boolean;
}) {
	return (
		<Sl.Root
			value={value}
			min={min}
			max={max}
			step={step}
			disabled={disabled}
			onValueChange={(v) => onChange(Array.isArray(v) ? v[0] : (v as number))}
			className="grid grid-cols-[88px_1fr_44px] items-center gap-2 data-[disabled]:opacity-40"
		>
			<Sl.Label className="truncate text-ink2">{label}</Sl.Label>
			<Sl.Control className="flex h-7 touch-none items-center" onDoubleClick={() => reset !== undefined && onChange(reset)}>
				<Sl.Track className="h-[3px] w-full rounded-full bg-raised-hi shadow-[inset_0_0_0_0.5px_var(--line)]">
					<Sl.Indicator className="rounded-full bg-ink2" />
					<Sl.Thumb
						aria-label={label}
						className="h-4 w-2 rounded-[3px] bg-ink outline-offset-2 has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-ink"
					/>
				</Sl.Track>
			</Sl.Control>
			<span className="tc text-right text-[11px] text-ink2">{format(value)}</span>
		</Sl.Root>
	);
}

export function Select<T extends string>({
	label,
	value,
	items,
	onChange,
	disabled,
	className = "",
}: {
	label: string;
	value: T;
	items: { value: T; label: string }[];
	onChange: (v: T) => void;
	disabled?: boolean;
	className?: string;
}) {
	return (
		<S.Root items={items} value={value} onValueChange={(v) => v !== null && onChange(v as T)} disabled={disabled}>
			<S.Trigger aria-label={label} className={`ctl ctl-raised min-w-0 justify-between! ${className}`}>
				<S.Value className="truncate" />
				<S.Icon>
					<Icon name="down" size={12} />
				</S.Icon>
			</S.Trigger>
			<S.Portal>
				<S.Positioner sideOffset={4} alignItemWithTrigger={false} className="z-50">
					<S.Popup className="pop max-h-[min(360px,var(--available-height))] min-w-[var(--anchor-width)] max-w-96 overflow-y-auto p-1">
						{items.map((i) => (
							<S.Item key={i.value} value={i.value} className="item pr-7">
								<S.ItemText className="truncate">{i.label}</S.ItemText>
								<S.ItemIndicator className="absolute right-3">
									<Icon name="check" size={13} />
								</S.ItemIndicator>
							</S.Item>
						))}
					</S.Popup>
				</S.Positioner>
			</S.Portal>
		</S.Root>
	);
}

export function Segments<T extends string>({
	label,
	value,
	items,
	onChange,
	className = "",
	disabled,
}: {
	label: string;
	value: T;
	items: { value: T; label: string; icon?: IconName; tip?: string }[];
	onChange: (v: T) => void;
	className?: string;
	disabled?: boolean;
}) {
	return (
		<ToggleGroup
			aria-label={label}
			value={[value]}
			disabled={disabled}
			onValueChange={(v) => v[0] && onChange(v[0] as T)}
			className={`flex h-7 gap-px rounded-ctl bg-track p-[2px] shadow-[inset_0_0_0_1px_var(--line)] data-[disabled]:opacity-40 ${className}`}
		>
			{items.map((i) => (
				<Toggle
					key={i.value}
					value={i.value}
					aria-label={i.tip ?? i.label}
					className="flex flex-1 items-center justify-center gap-1.5 rounded-[3.5px] px-2 text-label font-mid whitespace-nowrap text-ink2 transition-colors duration-[120ms] hover:text-ink data-[pressed]:bg-raised-hi data-[pressed]:text-ink data-[pressed]:shadow-[0_1px_2px_rgb(0_0_0/0.25)]"
				>
					{i.icon && <Icon name={i.icon} size={14} />}
					{i.label}
				</Toggle>
			))}
		</ToggleGroup>
	);
}

export function Color({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
	const [text, setText] = useState<string | null>(null);
	return (
		<div className="flex h-7 items-center gap-2">
			<span className="w-[88px] shrink-0 text-ink2">{label}</span>
			<label className="relative size-7 shrink-0 overflow-hidden rounded-ctl shadow-[0_0_0_1px_var(--line)] has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-ink">
				<span className="absolute inset-0" style={{ background: value }} />
				<input
					type="color"
					aria-label={label}
					value={value}
					onChange={(e) => onChange(e.target.value)}
					className="absolute inset-0 size-full opacity-0"
				/>
			</label>
			<input
				aria-label={`${label} hex value`}
				className="field tc text-[11px]"
				value={text ?? value}
				spellCheck={false}
				onChange={(e) => {
					setText(e.target.value);
					if (/^#[0-9a-f]{6}$/i.test(e.target.value)) onChange(e.target.value.toLowerCase());
				}}
				onBlur={() => setText(null)}
			/>
		</div>
	);
}

export function Modal({
	open,
	onOpenChange,
	title,
	description,
	children,
	width = 440,
}: {
	open: boolean;
	onOpenChange: (v: boolean) => void;
	title: string;
	description?: ReactNode;
	children: ReactNode;
	width?: number;
}) {
	const popup = useRef<HTMLDivElement>(null);
	return (
		<Dialog.Root open={open} onOpenChange={onOpenChange}>
			<Dialog.Portal>
				<Dialog.Backdrop className="fixed inset-0 z-40 bg-black/50 transition-opacity duration-150 data-[ending-style]:opacity-0 data-[starting-style]:opacity-0" />
				<Dialog.Popup
					ref={popup}
					// The main action when it is marked, otherwise the sheet itself, so Tab starts at the top.
					initialFocus={() =>
						popup.current?.querySelector<HTMLElement>("[data-focus], input[type=text], input:not([type])") ?? popup.current
					}
					className="pop fixed top-1/2 left-1/2 z-40 flex max-h-[calc(100vh-48px)] -translate-x-1/2 -translate-y-1/2 flex-col outline-none"
					style={{ width: `min(${width}px, calc(100vw - 32px))` }}
				>
					<header className="flex shrink-0 items-start justify-between gap-4 px-5 pt-4 pb-3">
						<div>
							<Dialog.Title className="text-head">{title}</Dialog.Title>
							{description && <Dialog.Description className="mt-0.5 text-ink2">{description}</Dialog.Description>}
						</div>
						<Dialog.Close className="ctl ctl-plain -mr-2 w-7 px-0!" aria-label="Close">
							<Icon name="close" />
						</Dialog.Close>
					</header>
					<div className="min-h-0 overflow-y-auto px-5 pb-5">{children}</div>
				</Dialog.Popup>
			</Dialog.Portal>
		</Dialog.Root>
	);
}

export function Confirm({
	open,
	onClose,
	title,
	body,
	action,
	onConfirm,
}: {
	open: boolean;
	onClose: () => void;
	title: string;
	body: string;
	action: string;
	onConfirm: () => void;
}) {
	return (
		<AlertDialog.Root open={open} onOpenChange={(v) => !v && onClose()}>
			<AlertDialog.Portal>
				<AlertDialog.Backdrop className="fixed inset-0 z-40 bg-black/50 transition-opacity duration-150 data-[ending-style]:opacity-0 data-[starting-style]:opacity-0" />
				<AlertDialog.Popup className="pop fixed top-1/2 left-1/2 z-40 w-[400px] -translate-x-1/2 -translate-y-1/2 p-5">
					<AlertDialog.Title className="text-head">{title}</AlertDialog.Title>
					<AlertDialog.Description className="mt-1 text-ink2">{body}</AlertDialog.Description>
					<div className="mt-5 flex justify-end gap-2">
						<AlertDialog.Close className="ctl ctl-raised">Keep</AlertDialog.Close>
						<Button
							look="main"
							onClick={() => {
								onConfirm();
								onClose();
							}}
						>
							{action}
						</Button>
					</div>
				</AlertDialog.Popup>
			</AlertDialog.Portal>
		</AlertDialog.Root>
	);
}

export function Bar({ value }: { value: number | null }) {
	return (
		<div
			role="progressbar"
			aria-valuemin={0}
			aria-valuemax={100}
			aria-valuenow={value === null ? undefined : Math.round(value * 100)}
			className="h-1 overflow-hidden rounded-full bg-raised-hi"
		>
			<div
				className={`h-full origin-left rounded-full bg-ink ${value === null ? "skeleton" : ""}`}
				style={{ transform: `scaleX(${value ?? 1})` }}
			/>
		</div>
	);
}

export function Group({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
	return (
		<section className="border-b border-line px-4 py-3.5 last:border-0">
			<div className="mb-1.5 flex h-7 items-center justify-between">
				<h3 className="text-body font-strong">{title}</h3>
				{action}
			</div>
			<div className="flex flex-col gap-1.5">{children}</div>
		</section>
	);
}
