/** The same limit is used for files that are dropped on Linux. */
export const MAX_PICTURE_FILE_SIZE = 100 * 1024 * 1024;

export function readPicture(file: File): Promise<string> {
	return new Promise((resolve, reject) => {
		const reader = new FileReader();
		reader.onload = () => resolve(reader.result as string);
		reader.onerror = () => reject(reader.error);
		reader.readAsDataURL(file);
	});
}

/** A picture that is filled with a single colour. */
export function colourPicture(colour: string): string | undefined {
	const canvas = Object.assign(document.createElement("canvas"), { width: 1, height: 1 });
	const context = canvas.getContext("2d");
	if (!context) return;
	context.fillStyle = colour;
	context.fillRect(0, 0, 1, 1);
	return canvas.toDataURL("image/png");
}
