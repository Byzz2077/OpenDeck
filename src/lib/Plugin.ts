/** An installed plugin, as it is described by the backend. */
export type Plugin = {
	id: string;
	name: string;
	author: string;
	icon: string;
	version: string;
	url: string | null;
	has_settings_interface: boolean;
	builtin: boolean;
	registered: boolean;
};

/** The lists of plugins leave out the ending that the folders of installed ones have. */
export function shortId(id: string): string {
	return id.endsWith(".sdPlugin") ? id.slice(0, -".sdPlugin".length) : id;
}
