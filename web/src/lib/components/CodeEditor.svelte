<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { errorLine } from '#lib/provisioning.ts';

	/**
	 * Plain text editor with line numbers, search and replace. `error` moves
	 * the cursor to the line that a validation message names for `filename`.
	 */
	let {
		id,
		label,
		value,
		filename,
		error = '',
		onchange
	}: {
		id: string;
		label: string;
		value: string;
		filename: string;
		error?: string;
		onchange: (next: string) => void;
	} = $props();

	let area = $state<HTMLTextAreaElement>();
	let gutter = $state<HTMLElement>();
	let find = $state('');
	let replacement = $state('');
	let found = $state('');
	const lines = $derived(value.split('\n').length);
	const numbers = $derived(Array.from({ length: lines }, (_, i) => i + 1).join('\n'));
	const badLine = $derived(errorLine(error, filename));

	function select(from: number, to: number) {
		if (!area) return;
		area.focus();
		area.setSelectionRange(from, to);
		const line = value.slice(0, from).split('\n').length;
		const height = area.scrollHeight / lines;
		area.scrollTop = Math.max(0, line * height - area.clientHeight / 2);
	}
	function goToLine(line: number) {
		const rows = value.split('\n');
		const from = rows.slice(0, line - 1).reduce((sum, row) => sum + row.length + 1, 0);
		select(from, from + (rows[line - 1]?.length ?? 0));
	}
	function next() {
		if (!find || !area) return;
		const text = value.toLowerCase();
		const needle = find.toLowerCase();
		let at = text.indexOf(needle, area.selectionEnd);
		if (at < 0) at = text.indexOf(needle);
		found = at < 0 ? t('editor.noMatch') : '';
		if (at >= 0) select(at, at + find.length);
	}
	function replaceAll() {
		if (!find) return;
		const parts = value.split(find);
		found = t('editor.replaced', { count: String(parts.length - 1) });
		if (parts.length > 1) onchange(parts.join(replacement));
	}
</script>

<div>
	<div class="mb-2 flex flex-wrap items-center gap-2">
		<input
			class="input input-sm !w-40"
			type="search"
			aria-label={t('editor.find')}
			placeholder={t('editor.find')}
			bind:value={find}
			onkeydown={(e) => {
				if (e.key !== 'Enter') return;
				e.preventDefault();
				next();
			}}
		/>
		<button type="button" class="btn btn-sm" onclick={next} disabled={!find}
			>{t('editor.next')}</button
		>
		<input
			class="input input-sm !w-40"
			aria-label={t('editor.replaceWith')}
			placeholder={t('editor.replaceWith')}
			bind:value={replacement}
		/>
		<button type="button" class="btn btn-sm" onclick={replaceAll} disabled={!find}
			>{t('editor.replaceAll')}</button
		>
		<span class="hint !mt-0" role="status">{found}</span>
		{#if badLine}
			<button type="button" class="btn btn-sm btn-danger" onclick={() => goToLine(badLine)}
				>{t('editor.goToLine', { line: String(badLine) })}</button
			>
		{/if}
	</div>
	<label for={id}>{label}</label>
	<div class="mt-1 flex h-[28rem] font-mono text-xs leading-5">
		<pre
			bind:this={gutter}
			class="overflow-hidden rounded-l-md border border-r-0 border-slate-300 bg-slate-100 py-2 pr-2 pl-3 text-right text-slate-500 select-none dark:border-slate-700 dark:bg-slate-900 dark:text-slate-400"
			aria-hidden="true">{numbers}{'\n\n'}</pre>
		<textarea
			bind:this={area}
			{id}
			class="input !mt-0 h-full min-w-0 flex-1 resize-none !rounded-l-none font-mono !text-xs !leading-5 whitespace-pre"
			wrap="off"
			{value}
			oninput={(e) => onchange(e.currentTarget.value)}
			onscroll={(e) => gutter && (gutter.scrollTop = e.currentTarget.scrollTop)}
			spellcheck="false"
			autocapitalize="off"
			autocomplete="off"></textarea>
	</div>
</div>
