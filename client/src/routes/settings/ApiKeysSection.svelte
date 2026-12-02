<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { Ban, EllipsisVertical, KeyRound, ScrollText, Trash2 } from '@lucide/svelte';
	import {
		ApiKeyApiError,
		createApiKey,
		deleteApiKey,
		disableApiKey,
		listApiKeys,
		type ApiKey,
		type ApiPermission,
		type CreatedApiKey
	} from '#lib/api/index.js';
	import { dayjs, localiseDateTime } from '#lib/duration.js';

	type ExpirationOption = 'never' | '1_week' | '1_month' | '3_months' | '6_months';

	const expirationDurations: Record<ExpirationOption, number | null> = {
		never: null,
		'1_week': 7 * 24 * 60 * 60,
		'1_month': 30 * 24 * 60 * 60,
		'3_months': 90 * 24 * 60 * 60,
		'6_months': 180 * 24 * 60 * 60
	};

	let apiKeys = $state<ApiKey[]>([]);
	let loading = $state(true);
	let loadError: string | null = $state(null);
	let actionPendingId: string | null = $state(null);
	let statusMessage: string | null = $state(null);
	let statusIsError = $state(false);

	const setStatus = (message: string, isError = false) => {
		statusMessage = message;
		statusIsError = isError;
	};
	const clearStatus = () => {
		statusMessage = null;
		statusIsError = false;
	};

	const errorMessage = (error: unknown, fallback: string): string => {
		if (error instanceof ApiKeyApiError) {
			if (error.status === 400) return 'Invalid key details.';
			if (error.status === 401) return 'Your session has expired. Please log in again.';
			if (error.status === 404) return 'This key no longer exists.';
			if (error.status === 429) return 'Too many attempts, retry later.';
			if (error.status === 503) return 'Service unavailable, retry later.';
		}
		return fallback;
	};

	const refresh = async (): Promise<void> => {
		try {
			apiKeys = await listApiKeys();
			loadError = null;
		} catch (error) {
			loadError = errorMessage(error, 'Could not load your API keys.');
		} finally {
			loading = false;
		}
	};

	onMount(() => {
		void refresh();
	});

	const isExpired = (key: ApiKey): boolean =>
		key.expire_at !== null && dayjs(key.expire_at).isBefore(dayjs());

	const isInactive = (key: ApiKey): boolean => key.disabled_at !== null || isExpired(key);

	// --- Create ---

	let name = $state('');
	let permission = $state<ApiPermission>('read');
	let expiration = $state<ExpirationOption>('never');
	let createPending = $state(false);
	let createdKey: CreatedApiKey | null = $state(null);
	let copied = $state(false);
	let createdKeyDialog: HTMLDialogElement;

	const expirationSeconds = $derived(expirationDurations[expiration]);

	const submitCreate = async (): Promise<void> => {
		if (name.trim().length === 0 || createPending) {
			return;
		}
		createPending = true;
		copied = false;
		clearStatus();
		try {
			createdKey = await createApiKey(name.trim(), permission, expirationSeconds);
			name = '';
			permission = 'read';
			expiration = 'never';
			createdKeyDialog?.showModal();
			await refresh();
		} catch (error) {
			setStatus(errorMessage(error, 'Could not create the API key.'), true);
		} finally {
			createPending = false;
		}
	};

	const closeCreatedKeyDialog = (): void => {
		createdKeyDialog.close();
	};

	const handleCreatedKeyDialogClosed = (): void => {
		createdKey = null;
		copied = false;
	};

	/**
	 * Copies text with a fallback for non-secure contexts (plain HTTP, some embedded browsers),
	 * where `navigator.clipboard` is unavailable or denied.
	 */
	const copyText = async (text: string): Promise<boolean> => {
		try {
			if (navigator.clipboard?.writeText) {
				await navigator.clipboard.writeText(text);
				return true;
			}
		} catch {
			// Fall through to the legacy copy path below.
		}

		const textarea = document.createElement('textarea');
		textarea.value = text;
		textarea.setAttribute('readonly', '');
		textarea.style.position = 'fixed';
		textarea.style.opacity = '0';
		document.body.appendChild(textarea);
		textarea.focus();
		textarea.select();
		textarea.setSelectionRange(0, textarea.value.length);
		try {
			return document.execCommand('copy');
		} catch {
			return false;
		} finally {
			document.body.removeChild(textarea);
		}
	};

	const copyCreatedKey = async (): Promise<void> => {
		if (createdKey === null) {
			return;
		}
		if (await copyText(createdKey.value)) {
			copied = true;
		} else {
			setStatus('Could not copy the key: select it and copy it manually.', true);
		}
	};

	// --- Lifecycle ---

	const disable = async (key: ApiKey): Promise<void> => {
		if (actionPendingId !== null) {
			return;
		}
		actionPendingId = key.id;
		clearStatus();
		try {
			await disableApiKey(key.id);
			setStatus(`"${key.name}" has been disabled.`);
			await refresh();
		} catch (error) {
			setStatus(errorMessage(error, 'Could not disable the API key.'), true);
		} finally {
			actionPendingId = null;
		}
	};

	const remove = async (key: ApiKey): Promise<void> => {
		if (actionPendingId !== null) {
			return;
		}
		if (!window.confirm(`Delete "${key.name}"? Its activity log will also be deleted.`)) {
			return;
		}
		actionPendingId = key.id;
		clearStatus();
		try {
			await deleteApiKey(key.id);
			setStatus(`"${key.name}" has been deleted.`);
			await refresh();
		} catch (error) {
			setStatus(errorMessage(error, 'Could not delete the API key.'), true);
		} finally {
			actionPendingId = null;
		}
	};
</script>

{#snippet keyStatus(key: ApiKey)}
	<div class="flex flex-wrap justify-end gap-1">
		{#if key.disabled_at !== null}
			<span class="badge badge-ghost badge-sm">Disabled</span>
		{/if}
		{#if isExpired(key)}
			<span class="badge badge-sm badge-error">Expired</span>
		{/if}
		{#if !isInactive(key)}
			<span class="badge badge-sm badge-success">Active</span>
		{/if}
	</div>
{/snippet}

{#snippet keyActions(key: ApiKey)}
	<a
		class="btn btn-sm sm:btn-xs"
		href={resolve('/settings/api-keys/[key_id]/activity', { key_id: key.id })}
		title="View activity log"
	>
		<ScrollText class="size-3.5 sm:size-3" />
		Activity
	</a>
	{#if !isInactive(key)}
		<button
			class="btn btn-sm sm:btn-xs"
			disabled={actionPendingId !== null}
			onclick={() => disable(key)}
		>
			<Ban class="size-3.5 sm:size-3" />
			Disable
		</button>
	{/if}
	<button
		class="btn btn-error btn-sm sm:btn-xs"
		disabled={actionPendingId !== null}
		onclick={() => remove(key)}
	>
		<Trash2 class="size-3.5 sm:size-3" />
		Delete
	</button>
{/snippet}

{#snippet keyMenu(key: ApiKey)}
	<div class="dropdown dropdown-end">
		<button tabindex="0" class="btn btn-square btn-ghost btn-sm" aria-label="Key actions">
			<EllipsisVertical class="size-4" />
		</button>
		<ul class="menu dropdown-content z-10 mt-1 w-44 rounded-box bg-base-100 p-2 shadow">
			<li>
				<a href={resolve('/settings/api-keys/[key_id]/activity', { key_id: key.id })}>
					<ScrollText class="size-4" />
					Activity
				</a>
			</li>
			{#if !isInactive(key)}
				<li>
					<button
						onclick={(event) => {
							event.currentTarget.blur();
							disable(key);
						}}
					>
						<Ban class="size-4" />
						Disable
					</button>
				</li>
			{/if}
			<li>
				<button
					class="text-error"
					onclick={(event) => {
						event.currentTarget.blur();
						remove(key);
					}}
				>
					<Trash2 class="size-4" />
					Delete
				</button>
			</li>
		</ul>
	</div>
{/snippet}

<fieldset class="mt-4 fieldset rounded-box border border-base-300 bg-base-100 p-4">
	<legend class="fieldset-legend">API keys</legend>

	<p class="text-xs opacity-70">
		API keys authenticate scripts and agents against the public API. A key is shown only once when
		created, so copy it immediately. Permissions are cumulative: <code>write</code> includes
		<code>read</code>, and <code>delete</code> includes both.
	</p>

	<div class="mt-4 rounded-box border border-base-300 p-3 sm:p-4">
		<h3 class="flex items-center gap-2 font-bold">
			<KeyRound class="size-4" />
			Create a key
		</h3>

		<div class="mt-3 flex flex-col gap-3">
			<div class="flex w-full flex-col gap-1">
				<label class="label w-full" for="api-key-name">Name</label>
				<input
					id="api-key-name"
					type="text"
					class="input w-full"
					placeholder="e.g. laptop sync script"
					bind:value={name}
					onkeypress={(e) => {
						if (e.key === 'Enter') {
							submitCreate();
						}
					}}
				/>
			</div>

			<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
				<div class="flex w-full flex-col gap-1">
					<label class="label w-full" for="api-key-permission">Permission</label>
					<select id="api-key-permission" class="select w-full" bind:value={permission}>
						<option value="read">Read (GET, HEAD, QUERY)</option>
						<option value="write">Write (read + POST, PUT, PATCH)</option>
						<option value="delete">Delete (write + DELETE)</option>
					</select>
				</div>

				<div class="flex w-full flex-col gap-1">
					<label class="label w-full" for="api-key-expiry">Expiration</label>
					<select id="api-key-expiry" class="select w-full" bind:value={expiration}>
						<option value="never">No expiry</option>
						<option value="1_week">1 week</option>
						<option value="1_month">1 month</option>
						<option value="3_months">3 months</option>
						<option value="6_months">6 months</option>
					</select>
				</div>
			</div>

			<p class="text-xs opacity-70">Expired keys can no longer authenticate.</p>

			<button
				class="btn self-start btn-primary btn-sm"
				disabled={name.trim().length === 0 || createPending}
				onclick={submitCreate}>Create key</button
			>
		</div>
	</div>

	<dialog class="modal" bind:this={createdKeyDialog} onclose={handleCreatedKeyDialogClosed}>
		<div class="modal-box">
			<h3 class="flex items-center gap-2 text-lg font-bold">
				<KeyRound class="size-5" />
				Your new API key
			</h3>
			<p class="mt-2 text-sm">
				Copy this value now. It cannot be retrieved again; if you lose it, create a new key.
			</p>

			{#if createdKey !== null}
				<input
					class="input mt-4 w-full font-mono"
					readonly
					value={createdKey.value}
					onclick={(e) => e.currentTarget.select()}
				/>
			{/if}

			{#if statusMessage && statusIsError}
				<p class="mt-2 text-error">{statusMessage}</p>
			{/if}

			<div class="modal-action">
				<button class="btn btn-primary" onclick={copyCreatedKey}>
					{copied ? 'Copied' : 'Copy key'}
				</button>
				<button class="btn" onclick={closeCreatedKeyDialog}>Done</button>
			</div>
		</div>
		<form method="dialog" class="modal-backdrop">
			<button>close</button>
		</form>
	</dialog>

	<div class="mt-4">
		<h3 class="font-bold">Existing keys</h3>

		{#if loading}
			<div class="flex justify-center p-4">
				<span class="loading loading-spinner"></span>
			</div>
		{:else if loadError !== null}
			<div class="mt-2 flex flex-col items-start gap-2">
				<p class="text-error">{loadError}</p>
				<button class="btn btn-primary btn-sm" onclick={refresh}>Retry</button>
			</div>
		{:else if apiKeys.length === 0}
			<p class="mt-2 text-sm opacity-70">You have no API keys yet.</p>
		{:else}
			<!-- Small widths -->
			<ul class="mt-2 flex flex-col gap-2 md:hidden">
				{#each apiKeys as key (key.id)}
					<li class="rounded-box border border-base-300 p-3">
						<div class="flex items-start justify-between gap-2">
							<div class="min-w-0">
								<div class="truncate font-bold">{key.name}</div>
								<div class="truncate font-mono text-xs opacity-60">{key.display}</div>
							</div>
							<div class="flex items-center gap-1">
								{@render keyStatus(key)}
								{@render keyMenu(key)}
							</div>
						</div>

						<dl class="mt-3 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
							<dt class="opacity-60">Permission</dt>
							<dd>
								<span class="badge badge-outline badge-sm">{key.permission}</span>
							</dd>
							<dt class="opacity-60">Expires</dt>
							<dd>{key.expire_at === null ? 'Never' : localiseDateTime(key.expire_at)}</dd>
						</dl>
					</li>
				{/each}
			</ul>

			<!-- Table for larger widths -->
			<div class="mt-2 hidden overflow-x-auto md:block">
				<table class="table table-sm">
					<thead>
						<tr>
							<th>Name</th>
							<th>Permission</th>
							<th>Expires</th>
							<th>Status</th>
							<th></th>
						</tr>
					</thead>
					<tbody>
						{#each apiKeys as key (key.id)}
							<tr>
								<td>
									<div class="font-bold">{key.name}</div>
									<div class="font-mono text-xs opacity-60">{key.display}</div>
								</td>
								<td><span class="badge badge-outline badge-sm">{key.permission}</span></td>
								<td>{key.expire_at === null ? 'Never' : localiseDateTime(key.expire_at)}</td>
								<td>{@render keyStatus(key)}</td>
								<td>
									<div class="flex flex-wrap justify-end gap-1">
										{@render keyActions(key)}
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}

		{#if statusMessage}
			<p class={statusIsError ? 'mt-2 text-error' : 'mt-2 text-info'}>{statusMessage}</p>
		{/if}
	</div>
</fieldset>
