<script lang="ts">
	import ClockClockwise from "phosphor-svelte/lib/ClockClockwise";
	import ClockCounterClockwise from "phosphor-svelte/lib/ClockCounterClockwise";
	import Gear from "phosphor-svelte/lib/Gear";
	import Heart from "phosphor-svelte/lib/Heart";
	import Scroll from "phosphor-svelte/lib/Scroll";
	import Star from "phosphor-svelte/lib/Star";
	import Popup from "./Popup.svelte";
	import Switch from "./Switch.svelte";

	import { buildInfo, isLinux, isWindows } from "$lib/buildInfo";
	import { listenWhileMounted } from "$lib/events";
	import { t } from "$lib/i18n";
	import { settings } from "$lib/settings";
	import { PRODUCT_NAME } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { message } from "@tauri-apps/plugin-dialog";

	let showPopup = false;

	listenWhileMounted<{ action: string; value: number }>("device_brightness", (payload) => {
		if (!$settings) return;
		let value = $settings.brightness;
		switch (payload.action) {
			case "increase":
				value += payload.value;
				break;
			case "decrease":
				value -= payload.value;
				break;
			default:
				value = payload.value;
				break;
		}
		$settings.brightness = Math.max(0, Math.min(100, value));
	});

	async function backupConfig() {
		await message($t("settings.backup_config.prompt"), { title: $t("settings.backup_config.title"), buttons: { ok: $t("dialog.ok") } });
		if (await invoke("backup_config_directory")) {
			await message($t("settings.backup_config.success.prompt"), { title: $t("settings.backup_config.success.title"), buttons: { ok: $t("dialog.ok") } });
		}
	}

	async function restoreConfig() {
		await message($t("settings.restore_config.prompt"), { title: $t("settings.restore_config.title"), buttons: { ok: $t("dialog.ok") } });
		await invoke("restore_config_directory");
	}

	function setSleepTimeout(input: HTMLInputElement) {
		const value = input.valueAsNumber;
		if ($settings && Number.isInteger(value) && value >= 0) $settings.sleep_timeout_minutes = value;
	}

	const LANGUAGES = {
		de: "Deutsch",
		en: "English",
		es: "Español",
		fr: "Français",
		pt_BR: "Português (Brasil)",
		sv: "Svenska",
		uk: "Українська",
		zh_CN: "中文",
		ja: "日本語",
		ko: "한국어",
	};
	const ROTATIONS = [0, 90, 180, 270];

	// Labels are shared with languages that end them with a colon, which this layout does not need.
	const label = (text: string) => text.replace(/\s*[:：]\s*$/, "");
</script>

<button class="px-3 py-2 font-medium text-neutral-200 hover:bg-neutral-700 transition-colors rounded-xl" on:click={() => (showPopup = true)}>
	{$t("settings.button")}
</button>

<Popup show={showPopup} title={$t("settings.button")} width="40rem" on:close={() => (showPopup = false)}>
	{#if $settings}
		<div class="flex flex-col gap-3">
			<section class="settings-group">
				<h3>{$t("settings.group.device")}</h3>
				<div class="flex flex-row items-center gap-6 py-3">
					<label for="settings-brightness" class="grow font-medium">{label($t("settings.brightness"))}</label>
					<input type="range" min="0" max="100" bind:value={$settings.brightness} class="w-48" id="settings-brightness" />
					<span class="w-10 text-right tabular-nums text-neutral-400">{$settings.brightness}%</span>
				</div>
				<div class="flex flex-row flex-wrap items-center gap-x-6 gap-y-2 py-3">
					<span class="grow font-medium">{label($t("settings.rotation"))}</span>
					<div class="flex flex-row gap-1 p-1 bg-neutral-700 rounded-2xl" role="group" aria-label={label($t("settings.rotation"))}>
						{#each ROTATIONS as rotation}
							<button
								class="h-9 px-3 font-medium rounded-xl {$settings.rotation == rotation ? 'bg-neutral-200 text-neutral-800' : ''}"
								on:click={() => $settings && ($settings.rotation = rotation)}
								aria-pressed={$settings.rotation == rotation}>{rotation}°</button
							>
						{/each}
					</div>
				</div>
				<div class="flex flex-row items-center gap-6 py-3">
					<label for="settings-sleep_timeout_minutes" class="grow min-w-0">
						<span class="block font-medium">{label($t("settings.sleep_timeout_minutes"))}</span>
						<span class="block text-sm leading-snug text-neutral-400">{$t("settings.sleep_timeout_minutes.tooltip")}</span>
					</label>
					<div class="flex flex-row shrink-0 items-center gap-2">
						<input
							type="number"
							min="0"
							value={$settings.sleep_timeout_minutes}
							on:input={(event) => setSleepTimeout(event.currentTarget)}
							class="w-18 h-11 px-3 text-center bg-neutral-700 rounded-xl"
							id="settings-sleep_timeout_minutes"
						/>
						<span class="text-neutral-400">{$t("settings.sleep_timeout_minutes.minutes")}</span>
					</div>
				</div>
				<Switch
					label={label($t("settings.sleep_when_computer_locked"))}
					description={$t("settings.sleep_when_computer_locked.tooltip")}
					bind:checked={$settings.sleep_when_computer_locked}
				/>
			</section>

			<section class="settings-group">
				<h3>{$t("settings.group.app")}</h3>
				<div class="flex flex-row items-center gap-6 py-3">
					<label for="settings-language" class="grow min-w-0">
						<span class="block font-medium">{label($t("settings.language"))}</span>
						<span class="block text-sm leading-snug text-neutral-400">{$t("settings.language.tooltip", { PRODUCT_NAME })}</span>
					</label>
					<div class="select-wrapper shrink-0">
						<select bind:value={$settings.language} class="h-11 pl-4! pr-10! border-0! rounded-xl!" id="settings-language">
							{#each Object.entries(LANGUAGES) as [code, name]}
								<option value={code}>{name}</option>
							{/each}
						</select>
					</div>
				</div>
				<Switch
					label={label($t("settings.background"))}
					description={$t("settings.background.tooltip", { PRODUCT_NAME })}
					bind:checked={$settings.background}
				/>
				<Switch
					label={label($t("settings.autolaunch"))}
					description={$isLinux ? $t("settings.autolaunch.tooltip.2", { PRODUCT_NAME }) : ""}
					bind:checked={$settings.autolaunch}
				/>
				<Switch label={label($t("settings.updatecheck"))} bind:checked={$settings.updatecheck} />
				<Switch label={label($t("settings.statistics"))} bind:checked={$settings.statistics} />
			</section>

			<section class="settings-group">
				<h3>{$t("settings.group.advanced")}</h3>
				{#if !$isWindows}
					<Switch
						label={label($t("settings.separatewine"))}
						description={$t("settings.separatewine.tooltip", { PRODUCT_NAME })}
						bind:checked={$settings.separatewine}
					/>
				{/if}
				<Switch label={label($t("settings.disableelgato"))} description={$t("settings.disableelgato.tooltip")} bind:checked={$settings.disableelgato} />
				<Switch label={label($t("settings.developer"))} description={$t("settings.developer.tooltip")} bind:checked={$settings.developer} />
				<div class="grid grid-cols-2 gap-2 pt-3 pb-2">
					<button class="popup-button" on:click={() => backupConfig()}><ClockCounterClockwise size="18" /> {$t("settings.backup_config.button")}</button>
					<button class="popup-button" on:click={() => restoreConfig()}><ClockClockwise size="18" /> {$t("settings.restore_config.button")}</button>
					<button class="popup-button" on:click={() => invoke("open_config_directory")}><Gear size="18" /> {$t("settings.open_config")}</button>
					<button class="popup-button" on:click={() => invoke("open_log_directory")}><Scroll size="18" /> {$t("settings.open_logs")}</button>
				</div>
			</section>

			<div class="px-2 text-xs text-neutral-400">
				{@html $buildInfo}
			</div>
		</div>
	{/if}

	<svelte:fragment slot="footer">
		<div class="flex flex-row items-center text-sm text-neutral-400">
			<span class="mr-1">
				{$t("settings.footer.1")}
				<button on:click={() => invoke("open_url", { url: "https://github.com/nekename/OpenDeck" })} class="underline">{$t("settings.footer.2")}</button>
			</span>
			<Star weight="fill" fill="yellow" />
			<span class="mx-1">
				{$t("settings.footer.3")}
				<button on:click={() => invoke("open_url", { url: "https://github.com/sponsors/nekename" })} class="underline">{$t("settings.footer.4")}</button>
			</span>
			<Heart weight="fill" fill="fuchsia" />
			<span class="ml-1">{$t("settings.footer.5")}</span>
		</div>
	</svelte:fragment>
</Popup>
