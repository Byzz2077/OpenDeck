<script lang="ts">
	import { t } from "$lib/i18n";
	import { profileName, type ProfileSection } from "$lib/profileNames";

	/** The options of a <select> for a page of a device. */
	export let sections: ProfileSection[];
</script>

{#each sections as { folder, groups } (folder)}
	<optgroup label={folder || $t("profile_manager.profiles")}>
		{#each groups.flatMap(({ pages }) => pages) as { id } (id)}
			<option value={id}>{profileName(id, groups)}</option>
		{/each}
	</optgroup>
{/each}
