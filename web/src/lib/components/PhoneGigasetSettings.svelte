<script lang="ts">
	import { api, type DectSystem, type PhoneAccount } from '#lib/api.ts';
	import { t, formatDateTime } from '#lib/i18n/index.svelte.ts';
	import type { PolicyView, Parameter, GigasetAsset, Window } from '#lib/gigaset.ts';
	import ErrorBox from './ErrorBox.svelte';
	import Tabs from './Tabs.svelte';
	import GigasetValues from './GigasetValues.svelte';
	import { errorMessage } from '#lib/util.ts';
	let {
		phoneId,
		mac,
		accounts,
		disabled = false
	}: { phoneId: string; mac: string; accounts: PhoneAccount[]; disabled?: boolean } = $props();
	let view = $state<PolicyView | null>(null),
		defaults = $state<PolicyView | null>(null),
		parameters = $state<Parameter[]>([]),
		models = $state<string[]>([]),
		dect = $state<DectSystem | null>(null),
		assets = $state<GigasetAsset[]>([]);
	let busy = $state(false),
		error = $state(''),
		message = $state(''),
		section = $state('base'),
		target = $state('system'),
		chosenModel = $state('S700H'),
		ipui = $state(''),
		cell = $state('');
	let artifacts = $state<{ base: string; handsets: Record<string, string> } | null>(null);
	let uploadKind = $state('firmware'),
		uploadModel = $state('S700H'),
		uploadVersion = $state(''),
		uploadFile = $state<File | null>(null);
	const row = $derived(target === 'tenant' ? defaults : view);
	const policy = $derived(row?.policy);
	const selected = $derived(policy?.handsets[ipui]);
	const cellChoices = $derived([
		...new Set([mac, ...(dect?.cells.map((c) => c.mac) ?? []), ...Object.keys(policy?.cells ?? {})])
	]);
	const handsetChoices = $derived([
		...new Set([
			...(dect?.handsets.map((h) => h.ipui) ?? []),
			...Object.keys(policy?.handsets ?? {})
		])
	]);
	function handsetLabel(value: string) {
		const handset = dect?.handsets.find((h) => h.ipui === value);
		const account = accounts.find((a) => a.device_id === handset?.device_id);
		return account ? `${account.display_name} · ${value}` : value;
	}
	const inherited = $derived(view?.defaults);
	const sections = $derived([
		{ id: 'base', label: t('gigaset.base') },
		{ id: 'handsets', label: t('gigaset.handsets') },
		{ id: 'schedules', label: t('gigaset.schedules') },
		{ id: 'assets', label: t('gigaset.assets') },
		{ id: 'maintenance', label: t('gigaset.maintenance') },
		{ id: 'status', label: t('gigaset.status') }
	]);
	$effect(() => {
		const id = phoneId;
		void load(id);
	});
	async function load(id: string) {
		busy = true;
		error = '';
		try {
			const [v, d, c, h, a] = await Promise.all([
				api.get<PolicyView>(`/phones/${id}/gigaset`),
				api.get<PolicyView>('/gigaset/defaults'),
				api.get<{ catalog: { parameters: Parameter[] }; models: string[] }>('/gigaset/catalog'),
				api.get<DectSystem>(`/phones/${id}/dect`),
				api.get<GigasetAsset[]>(`/phones/${id}/gigaset/assets`)
			]);
			view = v;
			defaults = d;
			parameters = c.catalog.parameters;
			models = c.models;
			dect = h;
			assets = a;
			ipui = h.handsets[0]?.ipui ?? '';
			cell = h.cells[0]?.mac ?? mac;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
	async function save() {
		if (!row) return;
		busy = true;
		error = '';
		message = '';
		try {
			const next = await api.put<PolicyView>(
				target === 'tenant' ? '/gigaset/defaults' : `/phones/${phoneId}/gigaset`,
				{ revision: row.revision, policy: row.policy }
			);
			if (target === 'tenant') {
				defaults = next;
				if (view) view.defaults = next.policy;
			} else view = next;
			artifacts = null;
			message = t('gigaset.saved');
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
	async function preview() {
		busy = true;
		error = '';
		try {
			artifacts = await api.post(`/phones/${phoneId}/gigaset/preview`);
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
	async function resync() {
		busy = true;
		error = '';
		try {
			const result = await api.post<{ notified: number }>(`/phones/${phoneId}/resync`, {
				reboot: false
			});
			message = t('gigaset.notified', { n: result.notified });
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
	function addHandset() {
		if (!policy || !ipui) return;
		policy.handsets[ipui] ??= {
			model: chosenModel,
			firmware: '',
			values: {},
			account: {},
			provisioning_window: 0,
			suota_window: 0
		};
	}
	function addWindow(updates: boolean) {
		if (!policy) return;
		const list = updates ? policy.update_windows : policy.windows;
		const slot = [1, 2].find((i) => !list.some((w) => w.slot === i));
		if (slot)
			list.push({
				slot,
				enabled: false,
				name: '',
				start: '03:00',
				days: ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'],
				force: false,
				duration: 120,
				asset_id: null
			});
	}
	function removeWindow(w: Window, updates: boolean) {
		if (!policy) return;
		if (updates) policy.update_windows = policy.update_windows.filter((v) => v !== w);
		else policy.windows = policy.windows.filter((v) => v !== w);
		for (const h of Object.values(policy.handsets)) {
			if (updates && h.suota_window === w.slot) h.suota_window = 0;
			if (!updates && h.provisioning_window === w.slot) h.provisioning_window = 0;
		}
	}
	async function upload() {
		if (!uploadFile) return;
		busy = true;
		error = '';
		try {
			const base64 = await new Promise<string>((resolve, reject) => {
				const reader = new FileReader();
				reader.onerror = () => reject(reader.error);
				reader.onload = () => resolve(String(reader.result).split(',')[1]);
				reader.readAsDataURL(uploadFile!);
			});
			await api.post(`/phones/${phoneId}/gigaset/assets`, {
				name: uploadFile.name,
				kind: uploadKind,
				model: uploadKind === 'firmware' ? uploadModel : '',
				version: uploadKind === 'firmware' ? uploadVersion : '',
				content_base64: base64
			});
			assets = await api.get(`/phones/${phoneId}/gigaset/assets`);
			uploadFile = null;
			message = t('gigaset.uploaded');
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
	async function removeAsset(id: string) {
		busy = true;
		error = '';
		try {
			await api.del(`/phones/${phoneId}/gigaset/assets/${id}`);
			assets = assets.filter((a) => a.id !== id);
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<section class="card space-y-4">
	<h2>{t('gigaset.title')}</h2>
	<p class="hint">{t('gigaset.intro')}</p>
	<p class="hint">{t('gigaset.hardwarePending')}</p>
	<p class="hint">{t('gigaset.mailboxHint')}</p>
	<ErrorBox {error} />{#if message}<p role="status">{message}</p>{/if}
	<div class="flex flex-wrap gap-2">
		<button class="btn" onclick={() => load(phoneId)} disabled={busy}>{t('common.refresh')}</button
		><button class="btn primary" onclick={save} disabled={busy || disabled || !policy}
			>{t('common.save')}</button
		><button class="btn" onclick={preview} disabled={busy}>{t('gigaset.preview')}</button><button
			class="btn"
			onclick={resync}
			disabled={busy || disabled}>{t('gigaset.resync')}</button
		>
	</div>
	<Tabs tabs={sections} bind:value={section} />
	{#if policy}<fieldset class="space-y-4" disabled={busy || disabled}>
			{#if section === 'base'}
				<label for="gs-target">{t('gigaset.policyTarget')}</label><select
					id="gs-target"
					class="input"
					bind:value={target}
					><option value="system">{t('gigaset.thisSystem')}</option><option value="tenant"
						>{t('gigaset.tenant')}</option
					></select
				>
				<label for="gs-version">{t('gigaset.baseFirmware')}</label><input
					id="gs-version"
					class="input"
					bind:value={policy.base_firmware}
					placeholder="2.71.1"
				/>
				<GigasetValues
					bind:values={policy.base}
					inherited={target === 'system' ? inherited?.base : {}}
					{parameters}
					scope="base"
					disabled={busy || disabled}
				/>
				<h3>{t('gigaset.accountDefaults')}</h3>
				<GigasetValues
					bind:values={policy.account_defaults}
					inherited={target === 'system' ? inherited?.account_defaults : {}}
					{parameters}
					scope="account"
					disabled={busy || disabled}
				/>
				{#if target === 'system'}<h3>{t('gigaset.radio')}</h3>
					<select class="input" aria-label={t('gigaset.cell')} bind:value={cell}
						>{#each cellChoices as value}<option {value}
								>{dect?.cells.find((c) => c.mac === value)?.name ?? value} ({value})</option
							>{/each}</select
					><button
						class="btn"
						onclick={() => {
							policy.cells[cell] ??= {};
						}}>{t('common.edit')}</button
					>{#if policy.cells[cell]}<GigasetValues
							bind:values={policy.cells[cell]}
							{parameters}
							scope="cell"
							disabled={busy || disabled}
						/><button
							class="btn"
							onclick={() => {
								delete policy.cells[cell];
							}}>{t('gigaset.stopManaging')}</button
						>{/if}{/if}
			{:else if section === 'handsets'}
				<label for="gs-hs-target">{t('gigaset.policyTarget')}</label><select
					id="gs-hs-target"
					class="input"
					bind:value={target}
					><option value="system">{t('gigaset.thisSystem')}</option><option value="tenant"
						>{t('gigaset.tenant')}</option
					></select
				>
				<h3>{t('gigaset.handsetDefaults')}</h3>
				<button
					class="btn"
					onclick={() => {
						policy.handset_defaults.languages_value = '0';
					}}>{t('gigaset.german')}</button
				><GigasetValues
					bind:values={policy.handset_defaults}
					inherited={target === 'system' ? inherited?.handset_defaults : {}}
					{parameters}
					scope="handset"
					disabled={busy || disabled}
				/>
				<h3>{t('gigaset.modelPolicy')}</h3>
				<select class="input" aria-label={t('gigaset.model')} bind:value={chosenModel}
					>{#each models as m}<option value={m}>{m}</option>{/each}</select
				><button
					class="btn"
					onclick={() => {
						policy.models[chosenModel] ??= {};
					}}>{t('common.edit')}</button
				>{#if policy.models[chosenModel]}<GigasetValues
						bind:values={policy.models[chosenModel]}
						{parameters}
						scope="handset"
						model={chosenModel}
						disabled={busy || disabled}
					/>{/if}
				{#if target === 'system'}<h3>{t('gigaset.individual')}</h3>
					<select class="input" aria-label={t('gigaset.handset')} bind:value={ipui}
						><option value="">{t('gigaset.chooseHandset')}</option
						>{#each handsetChoices as value}<option {value}>{handsetLabel(value)}</option
							>{/each}</select
					><button class="btn" onclick={addHandset} disabled={!ipui}>{t('common.edit')}</button>
					{#if selected}<div class="grid grid-cols-1 gap-3 @lg:grid-cols-2">
							<label
								>{t('gigaset.model')}<select class="input w-full" bind:value={selected.model}
									>{#each models as m}<option value={m}>{m}</option>{/each}</select
								></label
							><label
								>{t('gigaset.handsetFirmware')}<input
									class="input w-full"
									bind:value={selected.firmware}
								/></label
							><label
								>{t('gigaset.provisioningWindow')}<select
									class="input w-full"
									bind:value={selected.provisioning_window}
									><option value={0}>{t('common.disabled')}</option
									>{#each policy.windows as w}<option value={w.slot}>{w.slot}: {w.name}</option
										>{/each}</select
								></label
							><label
								>{t('gigaset.updateWindow')}<select
									class="input w-full"
									bind:value={selected.suota_window}
									><option value={0}>{t('common.disabled')}</option><option value={255}
										>{t('gigaset.manual')}</option
									>{#each policy.update_windows as w}<option value={w.slot}
											>{w.slot}: {w.name}</option
										>{/each}</select
								></label
							>
						</div>
						<GigasetValues
							bind:values={selected.values}
							inherited={{
								...inherited?.handset_defaults,
								...policy.handset_defaults,
								...inherited?.models[selected.model],
								...policy.models[selected.model]
							}}
							{parameters}
							scope="handset"
							model={selected.model}
							disabled={busy || disabled}
						/>
						<h3>{t('gigaset.account')}</h3>
						<GigasetValues
							bind:values={selected.account}
							inherited={policy.account_defaults}
							{parameters}
							scope="account"
							disabled={busy || disabled}
						/><button
							class="btn"
							onclick={() => {
								delete policy.handsets[ipui];
							}}>{t('gigaset.stopManaging')}</button
						>
					{/if}
				{/if}
			{:else if section === 'schedules'}
				{#if target === 'tenant'}<button class="btn" onclick={() => (target = 'system')}
						>{t('gigaset.thisSystem')}</button
					>{:else}
					<p class="hint">{t('gigaset.scheduleHint')}</p>
					{#each [false, true] as updates}<h3>
							{updates ? t('gigaset.updateWindows') : t('gigaset.provisioningWindows')}
						</h3>
						<button
							class="btn"
							onclick={() => addWindow(updates)}
							disabled={(updates ? policy.update_windows : policy.windows).length >= 2}
							>{t('common.add')}</button
						>
						{#each updates ? policy.update_windows : policy.windows as w (w.slot)}<fieldset
								class="space-y-2 rounded border p-3"
							>
								<legend>{w.slot}</legend><label
									><input type="checkbox" bind:checked={w.enabled} /> {t('common.enabled')}</label
								>
								<div class="grid grid-cols-1 gap-2 @lg:grid-cols-2">
									<label>{t('common.name')}<input class="input w-full" bind:value={w.name} /></label
									><label
										>{t('gigaset.start')}<input
											class="input w-full"
											type="time"
											bind:value={w.start}
										/></label
									>
								</div>
								<div class="flex flex-wrap gap-3">
									{#each ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'] as day, i}<label
											><input type="checkbox" value={day} bind:group={w.days} />
											{t(
												('gigaset.day' + i) as import('#lib/i18n/index.svelte.ts').MessageKey
											)}</label
										>{/each}
								</div>
								{#if updates}<label
										>{t('gigaset.duration')}<input
											class="input"
											type="number"
											min="1"
											max="1440"
											bind:value={w.duration}
										/></label
									><label
										>{t('gigaset.package')}<select class="input w-full" bind:value={w.asset_id}
											><option value={null}>—</option
											>{#each assets.filter((a) => a.kind === 'firmware') as a}<option value={a.id}
													>{a.model} {a.version} · {a.name}</option
												>{/each}</select
										></label
									>{:else}<label
										><input type="checkbox" bind:checked={w.force} /> {t('gigaset.force')}</label
									>{/if}<button class="btn" onclick={() => removeWindow(w, updates)}
									>{t('gigaset.remove')}</button
								>
							</fieldset>{/each}
					{/each}
				{/if}
			{:else if section === 'assets'}
				<p class="hint">{t('gigaset.assetsHint')}</p>
				<div class="grid grid-cols-1 gap-3 @lg:grid-cols-2">
					<label
						>{t('gigaset.kind')}<select class="input w-full" bind:value={uploadKind}
							><option value="firmware">{t('gigaset.firmware')}</option><option value="certificate"
								>{t('gigaset.certificate')}</option
							><option value="private_key">{t('gigaset.privateKey')}</option></select
						></label
					>{#if uploadKind === 'firmware'}<label
							>{t('gigaset.model')}<select class="input w-full" bind:value={uploadModel}
								>{#each models as m}<option value={m}>{m}</option>{/each}</select
							></label
						><label
							>{t('gigaset.handsetFirmware')}<input
								class="input w-full"
								bind:value={uploadVersion}
							/></label
						>{/if}<label
						>{t('gigaset.file')}<input
							class="input w-full"
							type="file"
							onchange={(e) => (uploadFile = e.currentTarget.files?.[0] ?? null)}
						/></label
					>
				</div>
				<button
					class="btn"
					onclick={upload}
					disabled={busy || !uploadFile || uploadFile.size > 67108864}>{t('gigaset.upload')}</button
				>
				{#each assets as a}<div class="flex flex-wrap items-center justify-between gap-2">
						<div class="min-w-0">
							<p class="break-all">
								{a.name} · {a.model}
								{a.version} ({Math.ceil(a.size / 1024)} KiB)
							</p>
							<code class="break-all text-xs">SHA-256: {a.sha256}</code>
						</div>
						<button class="btn" onclick={() => removeAsset(a.id)} disabled={busy}
							>{t('gigaset.remove')}</button
						>
					</div>{/each}
			{:else if section === 'maintenance'}
				{#if target === 'tenant'}<button class="btn" onclick={() => (target = 'system')}
						>{t('gigaset.thisSystem')}</button
					>{:else}
					<p class="hint">{t('gigaset.maintenanceHint')}</p>
					<label
						><input type="checkbox" bind:checked={policy.maintenance_armed} />
						{t('gigaset.arm')}</label
					><button
						class="btn"
						onclick={() => {
							policy.maintenance_armed = false;
							void save();
						}}
						disabled={busy}>{t('gigaset.confirm')}</button
					>
					<h3>{t('gigaset.network')}</h3>
					<label
						><input
							type="checkbox"
							checked={!!policy.network}
							onchange={(e) =>
								(policy.network = e.currentTarget.checked
									? {
											mode: 'dhcp',
											address: '',
											netmask: '',
											gateway: '',
											dns: [],
											vlan: null,
											priority: 0
										}
									: null)}
						/>
						{t('gigaset.manageNetwork')}</label
					>
					{#if policy.network}<div class="grid grid-cols-1 gap-2 @lg:grid-cols-2">
							<label
								>{t('gigaset.addressMode')}<select
									class="input w-full"
									bind:value={policy.network.mode}
									><option value="dhcp">DHCP</option><option value="static"
										>{t('gigaset.static')}</option
									></select
								></label
							>{#each ['address', 'netmask', 'gateway'] as field}<label
									>{t(('gigaset.' + field) as import('#lib/i18n/index.svelte.ts').MessageKey)}<input
										class="input w-full"
										value={policy.network[field as 'address']}
										oninput={(e) => {
											if (policy.network)
												policy.network[field as 'address'] = e.currentTarget.value;
										}}
									/></label
								>{/each}<label
								>DNS<input
									class="input w-full"
									value={policy.network.dns.join(';')}
									oninput={(e) => {
										if (policy.network)
											policy.network.dns = e.currentTarget.value.split(';').filter(Boolean);
									}}
								/></label
							><label
								>VLAN<input
									class="input w-full"
									type="number"
									min="0"
									max="4094"
									value={policy.network.vlan ?? ''}
									oninput={(e) => {
										if (policy.network)
											policy.network.vlan =
												e.currentTarget.value === '' ? null : Number(e.currentTarget.value);
									}}
								/></label
							><label
								>{t('gigaset.priority')}<input
									class="input w-full"
									type="number"
									min="0"
									max="7"
									bind:value={policy.network.priority}
								/></label
							>
						</div>{/if}
					<h3>{t('gigaset.trust')}</h3>
					{#each assets.filter((a) => a.kind === 'certificate') as a}<label class="block"
							><input type="checkbox" value={a.id} bind:group={policy.ca_certificates} />
							{a.name}</label
						>{/each}
					<h3>{t('gigaset.clientCertificate')}</h3>
					<label
						><input
							type="checkbox"
							checked={!!policy.client_certificate}
							onchange={(e) =>
								(policy.client_certificate = e.currentTarget.checked
									? { certificate: '', key: '' }
									: null)}
						/>
						{t('gigaset.manageClient')}</label
					>{#if policy.client_certificate}<label
							>{t('gigaset.certificate')}<select
								class="input w-full"
								bind:value={policy.client_certificate.certificate}
								><option value="">—</option
								>{#each assets.filter((a) => a.kind === 'certificate') as a}<option value={a.id}
										>{a.name}</option
									>{/each}</select
							></label
						><label
							>{t('gigaset.privateKey')}<select
								class="input w-full"
								bind:value={policy.client_certificate.key}
								><option value="">—</option
								>{#each assets.filter((a) => a.kind === 'private_key') as a}<option value={a.id}
										>{a.name}</option
									>{/each}</select
							></label
						>{/if}
					<h3>{t('gigaset.tlsProfiles')}</h3>
					<p class="hint">{t('gigaset.tlsHint')}</p>
					<button
						class="btn"
						onclick={() =>
							policy.security_profiles.push({
								name: '',
								certificate_path: '',
								key_path: '',
								key_password: '',
								services: []
							})}>{t('common.add')}</button
					>{#each policy.security_profiles as profile, i}<fieldset
							class="space-y-2 rounded border p-3"
						>
							<label
								>{t('common.name')}<input class="input w-full" bind:value={profile.name} /></label
							><label
								>{t('gigaset.certificatePath')}<input
									class="input w-full"
									bind:value={profile.certificate_path}
								/></label
							><label
								>{t('gigaset.keyPath')}<input
									class="input w-full"
									bind:value={profile.key_path}
								/></label
							><label
								>{t('gigaset.keyPassword')}<input
									class="input w-full"
									type="password"
									bind:value={profile.key_password}
									autocomplete="off"
								/></label
							>
							<div class="flex flex-wrap gap-3">
								{#each ['CPM', 'LDAP', 'Mosquitto', 'Provisioning', 'Sip', 'Swupdate', 'Syslog', 'WEB', 'XHTML', 'XML', 'XSI'] as service}<label
										><input type="checkbox" value={service} bind:group={profile.services} />
										{service}</label
									>{/each}
							</div>
							<button
								class="btn"
								onclick={() =>
									(policy.security_profiles = policy.security_profiles.filter(
										(_, index) => index !== i
									))}>{t('gigaset.remove')}</button
							>
						</fieldset>{/each}
				{/if}
			{:else if section === 'status'}
				<p>
					{t('gigaset.revision', {
						n: view?.revision ?? 0,
						defaults: view?.defaults_revision ?? 0
					})}
				</p>
				<p class="hint">{t('gigaset.downloadHint')}</p>
				{#each Object.entries(view?.downloaded ?? {}) as [name, download]}<p class="break-all">
						<code>{name}</code> · {formatDateTime(download.at)} · {download.revision}/{download.defaults_revision}
					</p>{/each}
			{/if}
		</fieldset>{/if}
	{#if artifacts}<details open>
			<summary>{t('gigaset.previewSaved')}</summary>
			<details>
				<summary>{t('gigaset.base')}</summary>
				<pre class="overflow-auto text-xs">{artifacts.base}</pre>
			</details>
			{#each Object.entries(artifacts.handsets) as [id, xml]}<details>
					<summary>{id}</summary>
					<pre class="overflow-auto text-xs">{xml}</pre>
				</details>{/each}
		</details>{/if}
</section>
