<script lang="ts">
	import { onMount } from 'svelte';
	import { beforeNavigate } from '$app/navigation';
	import {
		api,
		getText,
		postText,
		type PhoneListItem,
		type PhoneModel,
		type ProvisioningTemplate,
		type ProvisioningRevision
	} from '#lib/api.ts';
	import CodeEditor from '#lib/components/CodeEditor.svelte';
	import Modal from '#lib/components/Modal.svelte';
	import PageHeader from '#lib/components/PageHeader.svelte';
	import Tabs from '#lib/components/Tabs.svelte';
	import ErrorBox from '#lib/components/ErrorBox.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { can } from '#lib/session.svelte.ts';
	import { errorMessage } from '#lib/util.ts';
	import { lineDiff, parseTemplateFile } from '#lib/provisioning.ts';
	import { modelLabel, sortModels, vendorName } from '#lib/vendors.ts';
	type SourceProfile = {
		model: string;
		vendor: string;
		adapted: boolean;
		files: string[];
		source_paths?: Record<string, string>;
		reason?: string | null;
	};
	let sourceRevision = $state('');
	let sources = $state<SourceProfile[]>([]),
		models = $state<PhoneModel[]>([]),
		templates = $state<ProvisioningTemplate[]>([]),
		revisions = $state<ProvisioningRevision[]>([]);
	let tab = $state('sources'),
		sourceModel = $state('t41p'),
		sourceFile = $state(''),
		sourceText = $state(''),
		error = $state(''),
		busy = $state(false),
		message = $state('');
	let selected = $state(''),
		revision = $state(0),
		filename = $state('mac.cfg'),
		files = $state<Record<string, string>>({}),
		newModel = $state('t41p'),
		name = $state(''),
		dirty = $state(false);
	let phones = $state<PhoneListItem[]>([]),
		previewPhone = $state(''),
		compareWith = $state(0),
		dialogOpen = $state(false),
		dialogTitle = $state(''),
		dialogText = $state('');
	const modelPhones = $derived(phones.filter((p) => p.model === template?.model));
	const profile = $derived(sources.find((p) => p.model === sourceModel));
	const template = $derived(templates.find((p) => p.id === selected));
	const mayDiscard = () => !dirty || confirm(t('flow.unsaved'));
	beforeNavigate((nav) => {
		if (!mayDiscard()) nav.cancel();
	});
	/** Runs an action with the shared busy, error and message state. */
	async function run(action: () => Promise<string | void>) {
		busy = true;
		error = '';
		message = '';
		try {
			message = (await action()) ?? '';
		} catch (err) {
			error = errorMessage(err);
		} finally {
			busy = false;
		}
	}
	async function readSource() {
		try {
			sourceText = await getText(
				`/provisioning/library/source/${encodeURIComponent(profile?.source_paths?.[sourceFile] ?? `${sourceModel}/${sourceFile}`)}`
			);
		} catch (err) {
			error = errorMessage(err);
		}
	}
	async function selectSource() {
		sourceFile = profile?.files[0] ?? '';
		await readSource();
	}
	onMount(async () => {
		if (!can('phones.manage')) return;
		try {
			const library = await api.get<{ profiles: SourceProfile[]; revision?: string }>(
				'/provisioning/library'
			);
			sources = library.profiles;
			sourceRevision = library.revision?.slice(0, 7) ?? '';
			models = await api.get<PhoneModel[]>('/phone-models');
			templates = await api.get<ProvisioningTemplate[]>('/provisioning/templates');
			phones = await api.get<PhoneListItem[]>('/phones');
			await selectSource();
		} catch (err) {
			error = errorMessage(err);
		}
	});
	async function loadTemplate(id: string) {
		revisions = await api.get<ProvisioningRevision[]>(`/provisioning/templates/${id}/revisions`);
		selected = id;
		selectRevision(revisions[0]?.revision ?? 0);
		previewPhone = modelPhones[0]?.id ?? '';
	}
	function selectRevision(next: number) {
		revision = next;
		files = { ...(revisions.find((r) => r.revision === next)?.files ?? {}) };
		if (!(filename in files))
			filename = Object.keys(files).find((f) => f.includes('mac')) ?? Object.keys(files)[0] ?? '';
		compareWith = revisions.find((r) => r.revision < next)?.revision ?? 0;
		dirty = false;
	}
	const reloadTemplates = async () =>
		(templates = await api.get<ProvisioningTemplate[]>('/provisioning/templates'));
	const create = (copyFrom?: string) =>
		run(async () => {
			const result = await api.post<ProvisioningTemplate>(
				'/provisioning/templates',
				copyFrom
					? {
							name: `${template?.name ?? ''} (${t('prov.copy')})`.slice(0, 100),
							model: template?.model,
							copy_from: copyFrom,
							copy_revision: revision
						}
					: { name, model: newModel }
			);
			await reloadTemplates();
			await loadTemplate(result.id);
			return t('prov.draftCreated');
		});
	const save = () =>
		run(async () => {
			const result = await api.post<{ revision: number }>(
				`/provisioning/templates/${selected}/revisions`,
				{ files }
			);
			revisions = await api.get<ProvisioningRevision[]>(
				`/provisioning/templates/${selected}/revisions`
			);
			selectRevision(result.revision);
			return t('prov.draftSaved');
		});
	const activate = () =>
		run(async () => {
			await api.post(`/provisioning/templates/${selected}/activate`, { revision });
			await reloadTemplates();
			return t('prov.activated');
		});
	const remove = () => {
		if (!template || !confirm(t('common.confirmDelete', { name: template.name }))) return;
		return run(async () => {
			await api.del(`/provisioning/templates/${selected}`);
			selected = '';
			dirty = false;
			await reloadTemplates();
			return t('prov.templateDeleted');
		});
	};
	function show(title: string, text: string) {
		dialogTitle = title;
		dialogText = text;
		dialogOpen = true;
	}
	const preview = () =>
		run(async () => {
			const text = await postText(`/provisioning/templates/${selected}/preview`, {
				files,
				phone_id: previewPhone
			});
			show(t('prov.preview'), text);
		});
	function compare() {
		const old = revisions.find((r) => r.revision === compareWith)?.files ?? {};
		const parts = [...new Set([...Object.keys(old), ...Object.keys(files)])].flatMap((file) => {
			const diff = lineDiff(old[file] ?? '', files[file] ?? '');
			return diff ? [`=== ${file} ===\n${diff}`] : [];
		});
		show(
			t('prov.compareTitle', { from: String(compareWith) }),
			parts.join('\n\n') || t('prov.noDiff')
		);
	}
	function exportTemplate() {
		if (!template) return;
		const text = JSON.stringify({ name: template.name, model: template.model, files }, null, 2);
		const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
		const link = document.createElement('a');
		link.href = url;
		link.download = `${template.model}-r${revision}.json`;
		link.click();
		URL.revokeObjectURL(url);
	}
	async function importTemplate(input: HTMLInputElement) {
		const file = input.files?.[0];
		input.value = '';
		if (!file || !template || !mayDiscard()) return;
		error = '';
		message = '';
		try {
			if (file.size > 4_000_000) throw new Error('too large');
			const data = parseTemplateFile(await file.text());
			if (data.model !== template.model) {
				error = t('prov.importModel', { model: data.model });
				return;
			}
			files = data.files;
			if (!(filename in files)) filename = Object.keys(files)[0];
			dirty = true;
			message = t('prov.imported');
		} catch {
			error = t('prov.importInvalid');
		}
	}
</script>

<div class="space-y-4">
	<PageHeader title={t('prov.libraryTitle')} back={{ href: '/phones', label: t('nav.phones') }} />
	<ErrorBox {error} />{#if message}<p role="status">{message}</p>{/if}
	{#if can('phones.manage')}
		<Tabs
			tabs={[
				{ id: 'sources', label: t('prov.sourceLibrary') },
				{ id: 'templates', label: t('prov.templates') }
			]}
			value={tab}
			onchange={(next) => (tab = next)}
		/>
		{#if tab === 'sources'}
			<section class="card space-y-3">
				<h2>{t('prov.sourceLibrary')}</h2>
				<p class="hint">{t('prov.sourceHint')}</p>
				<div class="grid grid-cols-1 gap-3 @lg:grid-cols-2">
					<label for="source-model"
						>{t('phones.model')}<select
							id="source-model"
							aria-label={t('phones.model')}
							class="input"
							bind:value={sourceModel}
							onchange={selectSource}
							>{#each sources as source}<option value={source.model}
									>{vendorName(source.vendor)} {source.model}</option
								>{/each}</select
						></label
					><label for="source-file"
						>{t('prov.file')}<select
							id="source-file"
							aria-label={t('prov.file')}
							class="input"
							bind:value={sourceFile}
							onchange={readSource}
							>{#each profile?.files ?? [] as file}<option value={file}>{file}</option
								>{/each}</select
						></label
					>
				</div>
				<p class="hint">
					{t(profile?.adapted ? 'prov.nativeAvailable' : 'prov.referenceOnly')} · MPL-1.1 · {sourceRevision}
				</p>
				{#if profile?.reason === 'no_source_template'}<p class="hint">
						{t('vendor.sourceGap')}
					</p>{/if}
				<label for="source-code"
					>{t('prov.source')}<textarea
						id="source-code"
						class="input min-h-80 font-mono text-xs"
						value={sourceText}
						readonly
						spellcheck="false"></textarea></label
				>
			</section>
		{:else}
			<section class="card space-y-3">
				<h2>{t('prov.cloneNative')}</h2>
				<p class="hint">{t('prov.cloneHint')}</p>
				<form
					class="grid grid-cols-1 items-end gap-3 @lg:grid-cols-3"
					onsubmit={(e) => {
						e.preventDefault();
						if (mayDiscard()) create();
					}}
				>
					<label for="template-name"
						>{t('common.name')}<input
							id="template-name"
							class="input"
							bind:value={name}
							required
							maxlength="100"
						/></label
					><label for="template-model"
						>{t('phones.model')}<select
							id="template-model"
							aria-label={t('phones.model')}
							class="input"
							bind:value={newModel}
							>{#each sortModels(models) as model}<option value={model.id}
									>{modelLabel(model)}</option
								>{/each}</select
						></label
					><button class="btn btn-primary" disabled={busy}>{t('prov.clone')}</button>
				</form>
			</section>
			<section class="card space-y-3">
				<h2>{t('prov.templates')}</h2>
				<label for="template-select"
					>{t('prov.template')}<select
						id="template-select"
						aria-label={t('prov.template')}
						class="input"
						value={selected}
						onchange={(e) => {
							const next = e.currentTarget.value;
							if (mayDiscard()) run(() => loadTemplate(next));
							else e.currentTarget.value = selected;
						}}
						><option value="" disabled>{t('prov.selectTemplate')}</option
						>{#each templates as item}<option value={item.id}>{item.name} · {item.model}</option
							>{/each}</select
					></label
				>
				{#if template}<div class="grid grid-cols-1 gap-3 @lg:grid-cols-2">
						<label for="template-revision"
							>{t('prov.revision')}<select
								id="template-revision"
								aria-label={t('prov.revision')}
								class="input"
								value={revision}
								onchange={(e) => {
									if (mayDiscard()) {
										error = '';
										message = '';
										selectRevision(Number(e.currentTarget.value));
									} else e.currentTarget.value = String(revision);
								}}
								>{#each revisions as item}<option value={item.revision}
										>r{item.revision}{item.revision === template.active_revision
											? ` · ${t('prov.active')}`
											: ''}</option
									>{/each}</select
							></label
						><label for="template-file"
							>{t('prov.file')}<select
								id="template-file"
								aria-label={t('prov.file')}
								class="input"
								bind:value={filename}
								>{#each Object.keys(files) as file}<option value={file}>{file}</option
									>{/each}</select
							></label
						>
					</div>
					<p class="hint">{t('prov.usedBy', { count: String(template.phones) })}</p>
					<CodeEditor
						id="template-code"
						label={t('prov.source')}
						{filename}
						{error}
						value={files[filename] ?? ''}
						onchange={(next) => {
							files = { ...files, [filename]: next };
							dirty = true;
						}}
					/>
					<p class="hint">{t('prov.templateHint')}</p>
					<div class="grid grid-cols-1 items-end gap-3 @lg:grid-cols-2">
						<div class="flex items-end gap-2">
							<label class="min-w-0 flex-1" for="template-phone"
								>{t('prov.previewPhone')}<select
									id="template-phone"
									aria-label={t('prov.previewPhone')}
									class="input"
									bind:value={previewPhone}
									disabled={!modelPhones.length}
									>{#each modelPhones as phone}<option value={phone.id}
											>{phone.name || phone.mac}</option
										>{:else}<option value="">{t('prov.noModelPhone')}</option>{/each}</select
								></label
							><button class="btn" onclick={preview} disabled={!previewPhone}
								>{t('prov.preview')}</button
							>
						</div>
						<div class="flex items-end gap-2">
							<label class="min-w-0 flex-1" for="template-compare"
								>{t('prov.compareWith')}<select
									id="template-compare"
									aria-label={t('prov.compareWith')}
									class="input"
									bind:value={compareWith}
									>{#each revisions as item}<option value={item.revision}>r{item.revision}</option
										>{/each}</select
								></label
							><button class="btn" onclick={compare} disabled={!compareWith}
								>{t('prov.compare')}</button
							>
						</div>
					</div>
					<div class="flex flex-wrap justify-end gap-2">
						<button class="btn btn-danger" onclick={remove} disabled={busy || template.phones > 0}
							>{t('common.delete')}</button
						><button class="btn" onclick={() => create(selected)} disabled={busy || dirty}
							>{t('prov.duplicate')}</button
						><button class="btn" onclick={exportTemplate}>{t('prov.export')}</button><label
							class="btn cursor-pointer focus-within:outline-2 focus-within:outline-teal-500"
							>{t('prov.import')}<input
								type="file"
								accept=".json,application/json"
								class="sr-only"
								onchange={(e) => importTemplate(e.currentTarget)}
							/></label
						><button
							class="btn"
							onclick={() => mayDiscard() && selectRevision(revision)}
							disabled={busy || !dirty}>{t('roles.discard')}</button
						><button class="btn" onclick={save} disabled={busy || !dirty}
							>{t('prov.saveRevision')}</button
						><button
							class="btn btn-primary"
							onclick={activate}
							disabled={busy || dirty || revision === template.active_revision}
							>{t('prov.activate')}</button
						>
					</div>
				{/if}
			</section>
		{/if}
	{/if}
</div>

<Modal title={dialogTitle} bind:open={dialogOpen}>
	<pre class="scroll-x max-h-[65dvh] overflow-y-auto font-mono text-xs">{dialogText}</pre>
</Modal>
