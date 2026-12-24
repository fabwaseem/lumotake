// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useState } from "react";

/** An object URL for picture bytes, released when it is no longer shown. */
export function useBlobUrl(bytes: ArrayBuffer | undefined): string | null {
	const [url, setUrl] = useState<string | null>(null);
	useEffect(() => {
		if (!bytes?.byteLength) return setUrl(null);
		const u = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
		setUrl(u);
		return () => URL.revokeObjectURL(u);
	}, [bytes]);
	return url;
}
