<script lang="ts">
	import { t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import type { Values, Parameter } from '#lib/gigaset.ts';
	let {
		values = $bindable(),
		inherited = {},
		parameters,
		scope,
		model = '',
		disabled = false
	}: {
		values: Values;
		inherited?: Values;
		parameters: Parameter[];
		scope: string;
		model?: string;
		disabled?: boolean;
	} = $props();
	const labels: Record<string, MessageKey> = {
		languages_value: 'gigaset.field.language',
		handset_earpiece_vol_value: 'gigaset.field.earpiece',
		handset_speaker_vol_value: 'gigaset.field.speaker',
		handset_corded_hdst_vol_value: 'gigaset.field.headset',
		large_font_active: 'gigaset.field.largeFont',
		vibration_active: 'gigaset.field.vibration',
		key_illumination_brightness: 'gigaset.field.brightness',
		internal_calls_ringer_volume: 'gigaset.field.internalVolume',
		ringer_volume_line_1: 'gigaset.field.externalVolume',
		auto_keypadlock_active: 'gigaset.field.keypad',
		auto_answer_active: 'gigaset.field.autoAnswer',
		silent_charging_active: 'gigaset.field.charging',
		all_key_tones_active: 'gigaset.field.keyTones',
		confirmation_tones_active: 'gigaset.field.confirmTones',
		out_of_range_tones_active: 'gigaset.field.rangeTones',
		screensaver_selection: 'gigaset.field.screensaver',
		'WebUIAccounts.1.Password': 'gigaset.field.adminPassword',
		'SipProvider.{index}.TransportProtocol': 'gigaset.field.sipTransport',
		'SipProvider.{index}.CLIPSource': 'gigaset.field.callerName',
		'DmGlobal.0.CNIPOverAutolookup': 'gigaset.field.lookup'
	};
	function caption(name: string) {
		return labels[name] ? t(labels[name]) : name;
	}
	let filter = $state('');
	let chosen = $state('');
	let index = $state(0);
	const available = $derived(
		parameters.filter(
			(p) =>
				p.scope === scope &&
				(!model || !p.models.length || p.models.includes(model)) &&
				(p.name + ' ' + caption(p.name)).toLowerCase().includes(filter.toLowerCase())
		)
	);
	const selected = $derived(parameters.find((p) => p.scope === scope && p.name === chosen));
	function descriptor(name: string) {
		return parameters.find(
			(p) =>
				p.scope === scope &&
				(p.name === name ||
					(p.name.includes('{index}') &&
						name.startsWith(p.name.split('{index}')[0]) &&
						name.endsWith(p.name.split('{index}')[1])))
		);
	}
	$effect(() => {
		index = selected?.index_min ?? 0;
	});
	function add() {
		if (!chosen) return;
		const name = chosen.replace('{index}', String(index));
		const p = selected;
		values = {
			...values,
			[name]: p?.kind === 'enum' ? p.options[0] : p?.kind === 'integer' ? String(p.min ?? 0) : ''
		};
	}
</script>

<p class="hint">{t('gigaset.valuesHint')}</p>
<div class="flex flex-wrap gap-2">
	<input
		class="input min-w-0 flex-1"
		aria-label={t('gigaset.search')}
		placeholder={t('gigaset.search')}
		bind:value={filter}
		{disabled}
	/>
	<select
		class="input min-w-0 flex-1"
		aria-label={t('gigaset.parameter')}
		bind:value={chosen}
		{disabled}
		><option value="">{t('gigaset.parameter')}</option>{#each available as p}<option value={p.name}
				>{p.name}</option
			>{/each}</select
	>
	{#if selected?.name.includes('{index}')}<input
			class="input w-20"
			type="number"
			aria-label={t('gigaset.index')}
			min={selected.index_min ?? 0}
			max={selected.index_max ?? 0}
			bind:value={index}
			{disabled}
		/>{/if}
	<button class="btn" onclick={add} disabled={disabled || !chosen}>{t('common.add')}</button>
</div>
{#each Object.entries(values) as [name, value] (name)}
	{@const p = descriptor(name)}
	<div class="grid grid-cols-1 items-end gap-2 @lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto]">
		<div class="min-w-0">
			{#if labels[name]}<p>{caption(name)}</p>{/if}<code class="break-all text-xs">{name}</code
			>{#if p}<div class="hint">
					<a href={p.source} target="_blank" rel="noreferrer">{t('gigaset.documentation')}</a
					>{#if p.min_base}
						· {t('gigaset.fromFirmware', { version: p.min_base })}{/if}
				</div>{/if}
		</div>
		<div>
			{#if value === null}<p class="hint">
					{t('gigaset.suppressed')}
				</p>{:else if p?.kind === 'enum'}<select
					class="input w-full"
					aria-label={name}
					bind:value={values[name]}
					{disabled}
					>{#each p.options as option}<option value={option}>{option}</option>{/each}</select
				>{:else}<input
					class="input w-full"
					aria-label={name}
					type={p?.secret ? 'password' : p?.kind === 'integer' ? 'number' : 'text'}
					min={p?.min ?? undefined}
					max={p?.max ?? undefined}
					maxlength={p?.max_length}
					{value}
					oninput={(e) => {
						values[name] = e.currentTarget.value;
					}}
					autocomplete="off"
					{disabled}
				/>{/if}
		</div>
		<div class="flex gap-2">
			<button class="btn" {disabled} onclick={() => (values = { ...values, [name]: null })}
				>{t('gigaset.suppress')}</button
			><button
				class="btn"
				{disabled}
				onclick={() => {
					const next = { ...values };
					delete next[name];
					values = next;
				}}>{t('gigaset.remove')}</button
			>
		</div>
	</div>
{/each}
{#if Object.keys(inherited).length}<details>
		<summary>{t('gigaset.inherited')}</summary>{#each Object.entries(inherited) as [name, value]}<p
				class="break-all text-xs"
			>
				<code>{name}</code>: {value ?? '—'}
			</p>{/each}
	</details>{/if}
