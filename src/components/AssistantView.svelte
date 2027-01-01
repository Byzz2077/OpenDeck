<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import ArrowRight from "phosphor-svelte/lib/ArrowRight";
	import Sparkle from "phosphor-svelte/lib/Sparkle";
	import AssistantSettings from "./AssistantSettings.svelte";
	import DraftDeck from "./DraftDeck.svelte";
	import KeyImage from "./KeyImage.svelte";
	import Popup from "./Popup.svelte";
	import Switch from "./Switch.svelte";

	import { assistant, type Draft, type DraftChange, instanceIn, isOpen, parseSlot } from "$lib/assistant";
	import { t } from "$lib/i18n";
	import { actionCategories, describeSlot } from "$lib/keyPanel";
	import { loadProfiles, otherProfile, profileLists } from "$lib/profileLists";
	import { profileName } from "$lib/profileNames";
	import { settings } from "$lib/settings";
	import { profileManager } from "$lib/singletons";
	import { discoverQuery, selectedDraft, view } from "$lib/view";

	import { invoke } from "@tauri-apps/api/core";
	import { message } from "@tauri-apps/plugin-dialog";
	import { tick } from "svelte";

	export let devices: { [id: string]: DeviceInfo };
	export let selectedDevice: string;
	export let selectedProfile: string | undefined;

	$: draft = $assistant.drafts.find(({ id }) => id == $selectedDraft) ?? $assistant.drafts.find(isOpen) ?? $assistant.drafts[0];
	$: device = draft ? devices[draft.device] : undefined;

	let changes: DraftChange[] = [];
	let chosen: Set<DraftChange> = new Set();
	let profiles: { [id: string]: Profile } = {};
	let page = 0;
	let selected: DraftChange | undefined;
	let before = false;

	const sameChange = (a: DraftChange) => (b: DraftChange) => a.target == b.target && a.slot == b.slot;

	let loaded: number | undefined;
	$: load(draft, device);
	async function load(draft: Draft | undefined, device: DeviceInfo | undefined) {
		if (!draft || !device) {
			changes = [];
			loaded = undefined;
			return;
		}
		const result: DraftChange[] =
			draft.status == "accepted"
				? draft.profiles.flatMap(({ target, accepted }) => accepted.map((slot) => ({ target, slot, conflict: false })))
				: await invoke("get_draft_changes", { id: draft.id });
		// The target does not exist yet if the draft adds it.
		const existing: string[] = await invoke("get_profiles", { device: device.id });
		const ids = draft.profiles.flatMap(({ target, id }) => (existing.includes(target) ? [target, id] : [id]));
		const contents = Object.fromEntries(
			await Promise.all(ids.map(async (id) => [id, await invoke<Profile>("get_profile", { device: device.id, id })] as const)),
		);
		if (draft != $assistant.drafts.find(({ id }) => id == draft.id)) return;

		const known = loaded == draft.id ? changes : [];
		if (loaded != draft.id) {
			page = 0;
			before = false;
			selected = undefined;
		}
		loaded = draft.id;
		profiles = contents;
		// Keys come first, as they are what stands out on the deck.
		changes = result.sort((a, b) => Number(b.slot.startsWith("Keypad")) - Number(a.slot.startsWith("Keypad")));
		// Keys that the user has changed in the meantime are only replaced if they ask for it.
		const previouslyChosen = chosen;
		chosen = new Set(
			result.filter((change) => {
				const previous = known.find(sameChange(change));
				return previous?.conflict == change.conflict ? previouslyChosen.has(previous) : !change.conflict;
			}),
		);
		selected = selected && result.find(sameChange(selected));
	}

	// The deck is scaled to fit the space that is left for it.
	let availableWidth = 0;
	let availableHeight = 0;
	const CELL = 96;
	$: deckWidth = device ? device.columns * CELL : 1;
	$: deckHeight = device
		? device.rows * CELL + (device.encoders ? (deckWidth - 28) / device.encoders : 0) + (device.touchpoints + device.infobars ? 64 : 0) + 28
		: 1;

	$: current = draft?.profiles[page] ?? draft?.profiles[0];
	$: pageChanges = changes.filter(({ target }) => target == current?.target);
	$: if (!selected || selected.target != current?.target) selected = pageChanges[0];

	$: accepted = draft?.status == "accepted";
	$: oldInstance = selected && !accepted ? instanceIn(profiles[selected.target], selected.slot) : null;
	$: newInstance = selected && current ? instanceIn(profiles[accepted ? current.target : current.id], selected.slot) : null;
	$: details = Object.entries((newInstance?.children ? {} : newInstance?.settings) ?? {}).filter(
		([_, value]) => ["string", "number", "boolean"].includes(typeof value) && value !== "",
	);

	let busy = false;
	async function run(action: () => Promise<unknown>) {
		if (busy) return;
		busy = true;
		try {
			await action();
		} catch (error: any) {
			message(String(error), { title: $t("assistant.failed"), buttons: { ok: $t("dialog.ok") } });
		} finally {
			busy = false;
		}
	}

	async function openProfile(id: string) {
		if (draft && selectedDevice != draft.device) {
			selectedDevice = draft.device;
			await tick();
		}
		await $profileManager?.openProfile(id);
	}

	/** Shows a normal profile again if the draft is still open on the deck. */
	async function leave(draft: Draft) {
		const shown = draft.device == selectedDevice ? draft.profiles.find(({ id }) => id == selectedProfile) : undefined;
		if (!shown) return;
		const existing = await loadProfiles(draft.device);
		const isThere = existing.some(({ pages }) => pages.some(({ id }) => id == shown.target));
		const id = isThere ? shown.target : otherProfile(existing);
		if (id) await openProfile(id);
	}

	const accept = (draft: Draft) =>
		run(async () => {
			await invoke("accept_draft", { id: draft.id, changes: [...chosen] });
			await leave(draft);
		});

	const deny = (draft: Draft) =>
		run(async () => {
			await leave(draft);
			await invoke("deny_draft", { id: draft.id });
		});

	const undo = (draft: Draft) =>
		run(async () => {
			const added = draft.profiles.find((profile) => profile.new && profile.target == selectedProfile);
			if (added && draft.device == selectedDevice) {
				const other = otherProfile(await loadProfiles(draft.device), [added.target]);
				if (other) await openProfile(other);
			}
			const kept: number = await invoke("undo_draft", { id: draft.id });
			if (kept > 0) message($t("assistant.undo.kept", { n: kept }), { title: draft.title, buttons: { ok: $t("dialog.ok") } });
		});

	const tryOut = (id: string) =>
		run(async () => {
			await openProfile(id);
			$view = "deck";
		});

	let asking = false;
	let feedback = "";
	const ask = (draft: Draft) =>
		run(async () => {
			await invoke("request_draft_changes", { id: draft.id, feedback });
			try {
				await navigator.clipboard.writeText($t("assistant.ask.prompt", { id: draft.id, feedback }));
			} catch (error) {
				console.error("Could not copy the request", error);
			}
			asking = false;
			feedback = "";
		});

	$: status = !draft
		? ""
		: draft.status == "working"
			? draft.feedback
				? $t("assistant.status.asked", { client: draft.client })
				: $t("assistant.status.working", { client: draft.client })
			: draft.status == "ready"
				? $t("assistant.status.ready", { client: draft.client })
				: draft.status == "denied"
					? $t("assistant.status.denied")
					: draft.automatic
						? $t("assistant.status.automatic")
						: $t("assistant.status.accepted");
</script>

<section class="flex flex-row grow gap-4 min-h-0 p-5" aria-label={$t("view.assistant")}>
	<div class="flex flex-col grow gap-4 min-w-0 min-h-0 px-3 text-neutral-200">
		{#if !$settings?.assistant || !draft}
			<div class="flex flex-col items-start gap-5 max-w-xl m-auto">
				<span class="grid place-items-center w-20 h-20 bg-(--accent) text-neutral-800 rounded-3xl"><Sparkle size="42" weight="fill" /></span>
				<h1 class="font-bold text-4xl tracking-tight">{$settings?.assistant ? $t("assistant.none") : $t("assistant.intro")}</h1>
				<p class="text-lg leading-snug text-neutral-300">{$settings?.assistant ? $t("assistant.none.hint") : $t("assistant.intro.hint")}</p>
				{#if $settings && !$settings.assistant}
					<button class="main-button bg-(--accent) text-neutral-800" on:click={() => $settings && ($settings.assistant = true)}>
						{$t("assistant.turn_on")}
					</button>
				{/if}
			</div>
		{:else}
			<header class="shrink-0">
				<p class="text-neutral-300">{status}</p>
				<h1 class="font-bold text-4xl leading-tight tracking-tight line-clamp-2">{draft.title}</h1>
				{#if draft.feedback ?? draft.summary}
					<p class="mt-1 text-lg leading-snug text-neutral-300 line-clamp-2">{draft.feedback ? `“${draft.feedback}”` : draft.summary}</p>
				{/if}
			</header>

			{#if device && current}
				<div class="flex flex-row flex-wrap shrink-0 items-center gap-2">
					{#each draft.profiles as { target, new: added }, i (target)}
						<button
							class="chip {current.target == target ? 'bg-neutral-200 text-neutral-800' : 'bg-black/35 hover:bg-black/50'}"
							on:click={() => (page = i)}
							aria-pressed={current.target == target}
						>
							{profileName(target, $profileLists[draft.device])}{added ? ` (${$t("assistant.new")})` : ""}
						</button>
					{/each}
					{#if isOpen(draft) && !current.new}
						<button class="chip ml-auto bg-black/35 hover:bg-black/50" on:click={() => (before = !before)} aria-pressed={before}>
							{before ? $t("assistant.show_after") : $t("assistant.show_before")}
						</button>
					{/if}
				</div>

				<div class="flex grow min-h-0 overflow-hidden" bind:clientWidth={availableWidth} bind:clientHeight={availableHeight}>
					<div class="m-auto" style:zoom={Math.min(availableWidth / (deckWidth + 24), availableHeight / (deckHeight + 24), 1.3)}>
						<DraftDeck
							{device}
							name={current.target}
							profile={profiles[before || accepted ? current.target : current.id]}
							changes={pageChanges}
							{chosen}
							bind:selected
						/>
					</div>
				</div>

				{#if selected}
					{@const change = selected}
					<div class="flex flex-row shrink-0 items-center gap-3 p-3 bg-neutral-900 rounded-3xl">
						{#if oldInstance}
							<span class="shrink-0 w-14 h-14 overflow-hidden bg-key rounded-xl opacity-60"><KeyImage instance={oldInstance} /></span>
							<ArrowRight size="18" class="shrink-0 text-neutral-400" />
						{/if}
						<span class="shrink-0 w-14 h-14 overflow-hidden bg-key rounded-xl"><KeyImage instance={newInstance} /></span>
						<div class="grow min-w-0">
							<p class="font-semibold truncate">
								{newInstance ? newInstance.action.name : $t("assistant.cleared")}
								<span class="font-normal text-neutral-400">
									{describeSlot({ device: device.id, profile: "", ...parseSlot(change.slot) }, device, $t)}{newInstance
										? `, ${$actionCategories[newInstance.action.uuid] ?? newInstance.action.plugin}`
										: ""}
								</span>
							</p>
							{#if change.conflict}
								<p class="text-sm text-amber-300">{$t("assistant.conflict")}</p>
							{:else if newInstance?.children}
								<p class="text-sm text-neutral-400 truncate">{newInstance.children.map(({ action }) => action.name).join(", ")}</p>
							{:else if details.length > 0}
								<p class="text-sm text-neutral-400 line-clamp-2 wrap-anywhere">{details.map(([name, value]) => `${name}: ${value}`).join(", ")}</p>
							{/if}
						</div>
						{#if isOpen(draft)}
							<div class="shrink-0">
								<Switch
									label={$t("assistant.take")}
									checked={chosen.has(change)}
									on:change={({ detail }) => {
										if (detail) chosen.add(change);
										else chosen.delete(change);
										chosen = chosen;
									}}
								/>
							</div>
						{/if}
					</div>
				{/if}
			{:else if !device}
				<p class="m-auto text-lg text-neutral-300">{$t("assistant.disconnected")}</p>
			{:else}
				<div class="grow"></div>
			{/if}

			{#each draft.plugins as plugin (plugin.id)}
				<div class="flex flex-row shrink-0 items-center gap-3 p-3 pl-4 bg-neutral-900 rounded-3xl">
					<div class="grow min-w-0">
						<p class="font-semibold truncate">{$t("assistant.plugin", { name: plugin.name })}</p>
						<p class="text-sm text-neutral-400 line-clamp-2">{plugin.reason}</p>
					</div>
					<button
						class="popup-button shrink-0"
						on:click={() => {
							$discoverQuery = plugin.name;
							$view = "discover";
						}}
					>
						{$t("assistant.plugin.show")}
					</button>
				</div>
			{/each}

			<div class="flex flex-row flex-wrap shrink-0 gap-2.5">
				{#if isOpen(draft)}
					<button class="main-button bg-(--accent) text-neutral-800" on:click={() => accept(draft)} disabled={busy || chosen.size == 0}>
						{chosen.size == 1 ? $t("assistant.accept.one") : $t("assistant.accept", { n: chosen.size })}
					</button>
					{#if device && current}
						<button class="main-button bg-black/35" on:click={() => tryOut(current.id)} disabled={busy}>{$t("assistant.try")}</button>
					{/if}
					<button class="main-button bg-black/35" on:click={() => (asking = true)} disabled={busy}>{$t("assistant.ask")}</button>
					<button class="main-button bg-black/35" on:click={() => deny(draft)} disabled={busy}>{$t("assistant.deny")}</button>
				{:else if accepted}
					<button class="main-button bg-black/35" on:click={() => undo(draft)} disabled={busy || !device}>{$t("assistant.undo")}</button>
				{:else}
					<button class="main-button bg-black/35" on:click={() => run(() => invoke("restore_draft", { id: draft.id }))} disabled={busy}>
						{$t("assistant.restore")}
					</button>
				{/if}
			</div>
		{/if}
	</div>

	{#if $settings?.assistant}
		<AssistantSettings selected={draft} />
	{/if}
</section>

<Popup show={asking} title={$t("assistant.ask")} width="32rem" on:close={() => (asking = false)}>
	<div class="flex flex-col gap-3 pt-1">
		<!-- svelte-ignore a11y-autofocus -->
		<textarea
			bind:value={feedback}
			rows="4"
			maxlength="1000"
			class="w-full px-4 py-3 text-neutral-200 bg-neutral-700 rounded-2xl resize-none"
			placeholder={$t("assistant.ask.placeholder")}
			aria-label={$t("assistant.ask")}
			autofocus
		/>
		<p class="text-sm text-neutral-400">{$t("assistant.ask.hint")}</p>
		<button class="popup-button self-end bg-(--accent)! text-neutral-800!" on:click={() => draft && ask(draft)} disabled={!feedback.trim()}>
			{$t("assistant.ask.copy")}
		</button>
	</div>
</Popup>

<style>
	.main-button {
		height: 3rem;
		padding-inline: 1.2rem;
		border-radius: 1rem;
		font-weight: 600;
		transition: filter 0.15s;
	}

	.main-button:hover:not(:disabled) {
		filter: brightness(1.12);
	}

	.main-button:disabled {
		opacity: 0.45;
		cursor: default;
	}

	.chip {
		height: 2.25rem;
		padding-inline: 1rem;
		border-radius: 1.125rem;
		font-weight: 600;
		transition: background-color 0.15s;
	}
</style>
