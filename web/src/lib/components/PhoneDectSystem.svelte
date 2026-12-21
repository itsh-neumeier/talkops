<script lang="ts">
	// Gigaset DECT system (ADR 0054): base stations, DECT manager and the IPUI
	// registration of the handsets that use the accounts of the system.
	import {
		api,
		type DectCell,
		type DectHandset,
		type DectHandsetPhonebook,
		type DectSystem,
		type PhoneAccount,
		type PhonebookSection
	} from '#lib/api.ts';
	import { untrack } from 'svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { errorMessage } from '#lib/util.ts';
	import ErrorBox from './ErrorBox.svelte';

	let {
		phoneId,
		mac,
		accounts,
		disabled = false,
		onchanged = () => {}
	}: {
		phoneId: string;
		/** MAC of the phone = MAC of the DECT manager. */
		mac: string;
		accounts: PhoneAccount[];
		disabled?: boolean;
		/** Called after the DECT manager (and so the phone MAC) changed. */
		onchanged?: () => void;
	} = $props();

	let system = $state<DectSystem | null>(null);
	let sections = $state<PhonebookSection[]>([]);
	let cells = $state<DectCell[]>([]);
	let handsets = $state<Record<string, DectHandset>>({});
	let error = $state(''),
		message = $state(''),
		busy = $state(false);

	const blankHandset = (deviceId: string, index: number): DectHandset => ({
		device_id: deviceId,
		account_index: index,
		ipui: '',
		access_code: '',
		registration: 'register',
		phonebook: { sections: null, name: '' }
	});

	function apply(next: DectSystem) {
		system = next;
		cells = next.cells.map((c) => ({ ...c }));
		handsets = withBlanks(Object.fromEntries(next.handsets.map((h) => [h.device_id, { ...h }])));
	}

	/** Adds an empty entry for every account without handset data. */
	function withBlanks(map: Record<string, DectHandset>) {
		const next = { ...map };
		for (const a of accounts) next[a.device_id] ??= blankHandset(a.device_id, a.account_index);
		return next;
	}
	$effect(() => {
		void accounts;
		handsets = withBlanks(untrack(() => handsets));
	});

	$effect(() => {
		const id = phoneId;
		let cancelled = false;
		api
			.get<DectSystem>(`/phones/${id}/dect`)
			.then((r) => {
				if (!cancelled) apply(r);
			})
			.catch((e) => {
				if (!cancelled) error = errorMessage(e);
			});
		return () => {
			cancelled = true;
		};
	});

	$effect(() => {
		api
			.get<PhonebookSection[]>('/phonebook-sections')
			.then((r) => (sections = r))
			.catch((e) => (error = errorMessage(e)));
	});

	function addCell() {
		const first = cells.length === 0;
		// The first entry is this base: it becomes the DECT manager.
		cells = [
			...cells,
			{
				mac: first ? mac : '',
				name: '',
				role: first ? 'manager' : 'base',
				cluster: 1,
				sync_level: first ? 1 : 2,
				sync_lan_master: false,
				active: true
			}
		];
	}

	function makeManager(index: number) {
		cells = cells.map((c, i) => ({ ...c, role: i === index ? 'manager' : 'base' }));
	}

	/** Asks the base to fetch its file; returns the message for the user. */
	async function applyOnBase() {
		const r = await api.post<{ notified: number }>(`/phones/${phoneId}/resync`, { reboot: false });
		return t(r.notified === 0 ? 'dect.savedOffline' : 'dect.savedSynced');
	}

	const normalized = (value: string) => value.toLowerCase().replace(/[^0-9a-f]/g, '');
	const manager = $derived(cells.find((c) => c.role === 'manager'));
	const managerMoves = $derived(!!manager && normalized(manager.mac) !== normalized(mac));

	async function saveCells() {
		if (managerMoves && !confirm(t('dect.managerMoveConfirm', { mac: manager!.mac }))) return;
		busy = true;
		error = '';
		message = '';
		try {
			apply(await api.put<DectSystem>(`/phones/${phoneId}/dect/cells`, { cells }));
			const moved = managerMoves;
			message = await applyOnBase();
			if (moved) onchanged();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	/** Records the role that the base has; the device itself does not change. */
	async function saveRole(select: HTMLSelectElement) {
		busy = true;
		error = '';
		message = '';
		try {
			const next = await api.put<DectSystem>(`/phones/${phoneId}/dect/role`, {
				internal_telephony: select.value === 'internal'
			});
			// Unsaved input in the lists below stays.
			if (system) {
				system.internal_telephony = next.internal_telephony;
				system.max_handsets = next.max_handsets;
			}
			message = await applyOnBase();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			select.value = system?.internal_telephony ? 'internal' : 'standard';
			busy = false;
		}
	}

	async function saveHandset(account: PhoneAccount) {
		const h = handsets[account.device_id] ?? blankHandset(account.device_id, account.account_index);
		busy = true;
		error = '';
		message = '';
		try {
			const saved = await api.put<DectHandset>(
				`/phones/${phoneId}/dect/handsets/${account.device_id}`,
				{
					ipui: h.ipui,
					access_code: h.access_code || null,
					registration: h.registration
				}
			);
			// The phone book has its own button: unsaved input stays.
			handsets = { ...handsets, [account.device_id]: { ...saved, phonebook: h.phonebook } };
			if (system)
				system.handsets = [
					...system.handsets.filter((x) => x.device_id !== saved.device_id),
					saved
				];
			message = await applyOnBase();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	/** Central phone book for all handsets or a separate one for each. */
	async function savePhonebookMode(select: HTMLSelectElement) {
		busy = true;
		error = '';
		message = '';
		try {
			const next = await api.put<DectSystem>(`/phones/${phoneId}/dect/phonebooks`, {
				per_handset: select.value === 'handset'
			});
			if (system) system.handset_phonebooks = next.handset_phonebooks;
			message = await applyOnBase();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			select.value = system?.handset_phonebooks ? 'handset' : 'central';
			busy = false;
		}
	}

	function toggleSection(book: DectHandsetPhonebook, id: string, on: boolean) {
		const rest = (book.sections ?? []).filter((s) => s !== id);
		book.sections = on ? [...rest, id] : rest;
	}

	async function savePhonebook(account: PhoneAccount) {
		busy = true;
		error = '';
		message = '';
		try {
			const saved = await api.put<DectHandsetPhonebook>(
				`/phones/${phoneId}/dect/handsets/${account.device_id}/phonebook`,
				handsets[account.device_id].phonebook
			);
			handsets[account.device_id].phonebook = saved;
			message = await applyOnBase();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	async function removeHandset(account: PhoneAccount) {
		if (!confirm(t('dect.handsetRemoveConfirm', { number: account.extension_number }))) return;
		busy = true;
		error = '';
		try {
			await api.del(`/phones/${phoneId}/dect/handsets/${account.device_id}`);
			const next = { ...handsets };
			delete next[account.device_id];
			handsets = withBlanks(next);
			if (system)
				system.handsets = system.handsets.filter((x) => x.device_id !== account.device_id);
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	const stored = (deviceId: string) => system?.handsets.some((h) => h.device_id === deviceId);
</script>

<section class="card space-y-3">
	<h2>{t('dect.title')}</h2>
	<p class="hint">{t('dect.hint')}</p>
	<ErrorBox {error} />
	{#if message}<p class="text-sm text-emerald-700 dark:text-emerald-400">{message}</p>{/if}
	{#if system}
		<div class="max-w-md">
			<label for="dect-role">{t('dect.role')}</label>
			<select
				id="dect-role"
				class="input"
				disabled={disabled || busy}
				value={system.internal_telephony ? 'internal' : 'standard'}
				onchange={(e) => saveRole(e.currentTarget)}
			>
				<option value="standard">{t('dect.roleStandard')}</option>
				<option value="internal">{t('dect.roleInternal')}</option>
			</select>
		</div>
		<p class="hint">{t('dect.roleHint')}</p>
		{#if system.internal_telephony}<p class="hint">
				{t('dect.roleInternalHint', { n: system.max_handsets })}
			</p>{/if}

		<h3>{t('dect.cells')}</h3>
		<p class="hint">{t('dect.cellsHint', { n: system.max_cells })}</p>
		{#if cells.length === 0}
			<p class="text-sm text-slate-500">{t('dect.singleCell')}</p>
		{:else}
			<div class="scroll-x">
				<table class="table">
					<thead>
						<tr>
							<th>{t('dect.manager')}</th>
							<th>{t('phones.mac')}</th>
							<th>{t('common.name')}</th>
							<th>{t('dect.cluster')}</th>
							<th>{t('dect.syncLevel')}</th>
							<th>{t('dect.lanMaster')}</th>
							<th>{t('dect.active')}</th>
							<th></th>
						</tr>
					</thead>
					<tbody>
						{#each cells as c, i (i)}
							<tr>
								<td
									><input
										type="radio"
										name="dect-manager"
										aria-label={t('dect.manager')}
										checked={c.role === 'manager'}
										{disabled}
										onchange={() => makeManager(i)}
									/></td
								>
								<td
									><input
										class="input min-w-36 font-mono"
										aria-label={t('phones.mac')}
										{disabled}
										bind:value={c.mac}
									/></td
								>
								<td
									><input
										class="input min-w-28"
										aria-label={t('common.name')}
										maxlength="32"
										{disabled}
										bind:value={c.name}
									/></td
								>
								<td
									><input
										class="input w-20"
										type="number"
										min="1"
										max="10"
										aria-label={t('dect.cluster')}
										{disabled}
										bind:value={c.cluster}
									/></td
								>
								<td
									><input
										class="input w-20"
										type="number"
										min="0"
										max="15"
										aria-label={t('dect.syncLevel')}
										{disabled}
										bind:value={c.sync_level}
									/></td
								>
								<td
									><input
										type="checkbox"
										aria-label={t('dect.lanMaster')}
										{disabled}
										bind:checked={c.sync_lan_master}
									/></td
								>
								<td
									><input
										type="checkbox"
										aria-label={t('dect.active')}
										{disabled}
										bind:checked={c.active}
									/></td
								>
								<td
									><button
										type="button"
										class="btn btn-sm"
										title={t('common.delete')}
										{disabled}
										onclick={() => (cells = cells.filter((_, j) => j !== i))}>✕</button
									></td
								>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
		{#if managerMoves}<p class="hint">{t('dect.managerMoveHint')}</p>{/if}
		{#if !disabled}
			<div class="flex flex-wrap gap-2">
				<button
					type="button"
					class="btn"
					disabled={busy || cells.length >= system.max_cells}
					onclick={addCell}>{t('dect.addCell')}</button
				>
				<button type="button" class="btn btn-primary" disabled={busy} onclick={saveCells}
					>{t('dect.saveCells')}</button
				>
			</div>
		{/if}

		<div class="max-w-md">
			<label for="dect-books">{t('dect.books')}</label>
			<select
				id="dect-books"
				class="input"
				disabled={disabled || busy || (system.ldap_port === null && !system.handset_phonebooks)}
				value={system.handset_phonebooks ? 'handset' : 'central'}
				onchange={(e) => savePhonebookMode(e.currentTarget)}
			>
				<option value="central">{t('dect.booksCentral')}</option>
				<option value="handset">{t('dect.booksHandset')}</option>
			</select>
		</div>
		{#if system.ldap_port === null}
			<p class="hint">{t('dect.booksUnavailable')}</p>
		{:else if system.handset_phonebooks}
			<p class="hint">{t('dect.booksHandsetHint', { port: system.ldap_port })}</p>
		{:else}
			<p class="hint">{t('dect.directoryHint')}</p>
		{/if}

		<h3>{t('dect.handsets')}</h3>
		<p class="hint">{t('dect.handsetsHint')}</p>
		{#if accounts.length === 0}
			<p class="text-sm text-slate-500">{t('phones.noAccountsYet')}</p>
		{:else}
			<ul class="divide-y divide-slate-100 dark:divide-slate-800">
				{#each accounts.filter((x) => handsets[x.device_id]) as a (a.device_id)}
					{@const h = handsets[a.device_id]}
					<li class="grid grid-cols-1 gap-2 py-2 @xl:grid-cols-4 sm:items-end">
						<div>
							<span class="text-slate-500">{t('dect.handset')} {a.account_index}:</span>
							<span class="font-mono">{a.extension_number}</span>
							{a.display_name}
							<p class="hint">
								{stored(a.device_id)
									? h.registration === 'register'
										? t('dect.stateRegister')
										: t('dect.stateDeregister')
									: t('dect.stateMissing')}
							</p>
						</div>
						<div>
							<label for="ipui-{a.device_id}">{t('dect.ipui')}</label>
							<input
								id="ipui-{a.device_id}"
								class="input font-mono"
								placeholder="029e74a599"
								autocomplete="off"
								{disabled}
								bind:value={h.ipui}
							/>
						</div>
						<div>
							<label for="ac-{a.device_id}">{t('dect.accessCode')}</label>
							<input
								id="ac-{a.device_id}"
								class="input font-mono"
								inputmode="numeric"
								maxlength="4"
								autocomplete="off"
								placeholder={t('dect.accessCodeAuto')}
								{disabled}
								bind:value={h.access_code}
							/>
						</div>
						<div>
							<label for="reg-{a.device_id}">{t('dect.registration')}</label>
							<select id="reg-{a.device_id}" class="input" {disabled} bind:value={h.registration}>
								<option value="register">{t('dect.register')}</option>
								<option value="deregister">{t('dect.deregister')}</option>
							</select>
							{#if !disabled}<div class="mt-2 flex flex-wrap gap-2">
									<button
										type="button"
										class="btn btn-sm btn-primary"
										disabled={busy || !h.ipui}
										onclick={() => saveHandset(a)}>{t('common.save')}</button
									>
									{#if stored(a.device_id)}<button
											type="button"
											class="btn btn-sm"
											disabled={busy}
											onclick={() => removeHandset(a)}>{t('common.delete')}</button
										>{/if}
								</div>{/if}
						</div>
						{#if system.handset_phonebooks && stored(a.device_id)}
							<fieldset
								class="space-y-2 rounded-lg border border-slate-200 p-3 @xl:col-span-4 dark:border-slate-800"
								disabled={disabled || busy}
							>
								<legend class="px-1 text-sm font-medium">{t('dect.book')}</legend>
								<div class="max-w-xs">
									<label for="book-{a.device_id}">{t('dect.bookName')}</label>
									<input
										id="book-{a.device_id}"
										class="input"
										maxlength="20"
										autocomplete="off"
										placeholder={t('dect.bookNameDefault')}
										bind:value={h.phonebook.name}
									/>
								</div>
								<label class="flex items-center gap-2">
									<input
										type="checkbox"
										checked={h.phonebook.sections === null}
										onchange={(e) => (h.phonebook.sections = e.currentTarget.checked ? null : [])}
									/>
									{t('dect.bookInherit')}
								</label>
								{#if h.phonebook.sections !== null}
									<div class="flex flex-wrap gap-x-4 gap-y-2">
										{#each sections as s (s.id)}
											<label class="flex items-center gap-2">
												<input
													type="checkbox"
													checked={h.phonebook.sections.includes(s.id)}
													onchange={(e) =>
														toggleSection(h.phonebook, s.id, e.currentTarget.checked)}
												/>
												{s.name}
											</label>
										{:else}
											<p class="hint">{t('dect.bookNoSections')}</p>
										{/each}
									</div>
								{/if}
								{#if !disabled}<button
										type="button"
										class="btn btn-sm btn-primary"
										onclick={() => savePhonebook(a)}>{t('dect.bookSave')}</button
									>{/if}
							</fieldset>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
		<p class="hint">{t('dect.applyHint')}</p>
	{/if}
</section>
