import type { KeyType, PhoneProvisioning, ProvisioningKey } from './api.ts';

export function keyNeedsAccount(type: KeyType): boolean {
	return ['line', 'blf', 'speed_dial', 'pickup', 'voicemail', 'dtmf', 'intercom'].includes(type);
}
export function keyNeedsNumber(type: KeyType): boolean {
	return ['blf', 'speed_dial', 'pickup', 'dtmf', 'intercom', 'prefix'].includes(type);
}
export function putProvisioningKey(
	values: PhoneProvisioning,
	key: ProvisioningKey | null,
	group: string,
	slot: number
): PhoneProvisioning {
	const keys = (values.keys ?? []).filter((k) => k.group !== group || k.key !== slot);
	if (key) keys.push({ ...key });
	return { ...values, keys };
}
export function configurationDiff(before: string, after: string): string {
	const old = new Set(before.split('\n')),
		next = new Set(after.split('\n'));
	return [...old]
		.filter((line) => !next.has(line))
		.map((line) => '- ' + line)
		.concat([...next].filter((line) => !old.has(line)).map((line) => '+ ' + line))
		.join('\n');
}

/** Line that a template error names for a file, e.g. `(in mac.cfg:12)`. */
export function errorLine(message: string, filename: string): number | null {
	const at = message.lastIndexOf(`${filename}:`);
	if (at < 0) return null;
	const line = /^\d+/.exec(message.slice(at + filename.length + 1));
	return line ? Number(line[0]) : null;
}

/**
 * Changed lines of two texts in document order. Very different long texts
 * show the old part before the new part instead of a line match.
 */
export function lineDiff(before: string, after: string): string {
	const a = before.split('\n'),
		b = after.split('\n');
	let start = 0,
		endA = a.length,
		endB = b.length;
	while (start < endA && start < endB && a[start] === b[start]) start++;
	while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
		endA--;
		endB--;
	}
	const x = a.slice(start, endA),
		y = b.slice(start, endB);
	if (x.length * y.length > 4_000_000)
		return [...x.map((l) => `- ${l}`), ...y.map((l) => `+ ${l}`)].join('\n');
	// Longest common subsequence, from the end.
	const width = y.length + 1;
	const common = new Uint32Array((x.length + 1) * width);
	for (let i = x.length - 1; i >= 0; i--)
		for (let j = y.length - 1; j >= 0; j--)
			common[i * width + j] =
				x[i] === y[j]
					? common[(i + 1) * width + j + 1] + 1
					: Math.max(common[(i + 1) * width + j], common[i * width + j + 1]);
	const out: string[] = [];
	let i = 0,
		j = 0;
	while (i < x.length || j < y.length) {
		if (i < x.length && j < y.length && x[i] === y[j]) {
			i++;
			j++;
		} else if (
			i < x.length &&
			(j >= y.length || common[(i + 1) * width + j] >= common[i * width + j + 1])
		)
			out.push(`- ${x[i++]}`);
		else out.push(`+ ${y[j++]}`);
	}
	return out.join('\n');
}

/** Files of an exported template; throws when the text is not one. */
export function parseTemplateFile(text: string): {
	model: string;
	files: Record<string, string>;
} {
	const data = JSON.parse(text) as { model?: unknown; files?: unknown };
	const files = data?.files;
	if (
		typeof data?.model !== 'string' ||
		!files ||
		typeof files !== 'object' ||
		Array.isArray(files) ||
		!Object.keys(files).length ||
		Object.values(files).some((v) => typeof v !== 'string')
	)
		throw new Error('not a template file');
	return { model: data.model, files: files as Record<string, string> };
}
