<script lang="ts">
	import Navbar from '#ui/navigation/Navbar.svelte';
	import { resolve } from '$app/paths';
	import { Activity, MoveLeft } from '@lucide/svelte';
	import { localiseDateTime } from '#lib/duration.js';
	import type { PageProps } from './$types';
	import { isSome, none, some } from '#lib/Options.ts';

	let { data, params }: PageProps = $props();

	const errorMessage = (status: number | null): string => {
		if (status === 404) return 'This API key no longer exists.';
		if (status === 403) return 'This API key does not belong to your account.';
		if (status === 503) return 'Service unavailable, retry later.';
		return 'Could not load the activity log for this API key.';
	};

	let keyName = $derived(data.kind === 'success' ? some(data.key.name) : none());
</script>

<Navbar />

<div class="mx-auto mt-4 flex flex-col gap-4 sm:px-4">
	<a class="btn self-start btn-ghost btn-sm" href={resolve('/settings')}>
		<MoveLeft class="size-4" />
		Back to settings
	</a>

	<div class="rounded-box border border-base-300 bg-base-100 p-4">
		<h1 class="flex items-center gap-2 text-xl font-bold">
			<Activity class="size-5" />
			Activity for key
			{#if isSome(keyName)}
				:
				<span class="italic">
					{keyName.value}
				</span>
			{/if}
		</h1>
		<p class="mt-1 text-xs opacity-70">Key id: <span class="font-mono">{params.key_id}</span></p>

		{#if data.kind === 'error'}
			<p class="mt-4 text-error">{errorMessage(data.errorStatus)}</p>
		{:else}
			{#if data.activities.length === 0}
				<p class="mt-4 text-sm opacity-70">
					No activity has been recorded for this key yet. Successful mutating API requests are
					logged here.
				</p>
			{:else}
				<ul class="mt-4 flex flex-col gap-2">
					{#each data.activities as entry, index (index)}
						<li
							class="flex flex-col rounded-box border border-base-300 p-3 sm:flex-row sm:items-center sm:justify-between"
						>
							<span class="text-sm">{entry.activity}</span>
							<span class="text-xs opacity-60">{localiseDateTime(entry.timestamp)}</span>
						</li>
					{/each}
				</ul>
			{/if}
		{/if}
	</div>
</div>
