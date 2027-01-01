import type { ActionState } from "./ActionState.ts";
import type { Context } from "./Context.ts";

import { getWebserverUrl } from "./ports.ts";

import { invoke } from "@tauri-apps/api/core";

export function getImage(image: string | undefined, fallback: string | undefined): string {
	if (!image) return fallback ? getImage(fallback, undefined) : "/alert.png";
	if (image.startsWith("opendeck/")) return image.replace("opendeck", "");
	// Animations are stored with a still picture next to them, which is used wherever they are not played.
	if (!image.startsWith("data:")) return getWebserverUrl(isStoredAnimation(image) ? image.replace(/\.webp$/, ".png") : image);
	const svgxmlre = /^data:image\/svg\+xml(?!.*?;base64.*?)(?:;[\w=-]*)*,(.+)/;
	const base64re = /^data:image\/(apng|avif|gif|jpeg|png|svg\+xml|webp|bmp|x-icon|tiff);base64,([A-Za-z0-9+/]+={0,2})?/;
	if (svgxmlre.test(image)) {
		let svg = (svgxmlre.exec(image) as RegExpExecArray)[1].replace(/\;$/, "");
		try {
			svg = decodeURIComponent(svg);
		} catch {
			// The SVG isn't percent-encoded and contains literal percent signs.
		}
		if (!svg.includes("http://www.w3.org/2000/svg")) svg = svg.replace("<svg", '<svg xmlns="http://www.w3.org/2000/svg"');
		image = "data:image/svg+xml," + encodeURIComponent(svg);
	}
	if (base64re.test(image)) {
		const exec = base64re.exec(image)!;
		if (!exec[2]) return fallback ? getImage(fallback, undefined) : "/alert.png";
		else image = exec[0];
	}
	return image;
}

function isStoredAnimation(image: string): boolean {
	return /\d+-animation-[0-9a-f]+\.webp$/.test(image);
}

export class CanvasLock {
	currentLock = Promise.resolve();
	async lock() {
		let unlockNext: () => void;
		const willLock = new Promise<void>((resolve) => (unlockNext = resolve));
		const previousLock = this.currentLock;
		this.currentLock = willLock;
		await previousLock;
		return unlockNext!;
	}
}

/** Whether a picture that the user has chosen may be animated. */
export function isAnimated(image: string | null): image is string {
	return image != null && /^data:image\/(gif|webp);|\.(gif|webp)$/i.test(image);
}

function loadImage(source: string): Promise<HTMLImageElement> {
	const image = document.createElement("img");
	image.crossOrigin = "anonymous";
	image.src = source;
	return new Promise((resolve, reject) => {
		image.onload = () => resolve(image);
		image.onerror = reject;
	});
}

function createCanvas(width: number, height: number): HTMLCanvasElement {
	return Object.assign(document.createElement("canvas"), { width, height });
}

/** Draws with a rotation around the center of the canvas. */
function rotated(context: CanvasRenderingContext2D, rotation: number, draw: () => void) {
	const { width, height } = context.canvas;
	context.save();
	context.translate(width / 2, height / 2);
	context.rotate((rotation * Math.PI) / 180);
	context.translate(-width / 2, -height / 2);
	draw();
	context.restore();
}

function hasBackground(state: ActionState): boolean {
	return !state.background_colour.startsWith("#000000");
}

function drawPicture(context: CanvasRenderingContext2D, state: ActionState, image: HTMLImageElement) {
	const { width, height } = context.canvas;
	if (hasBackground(state)) {
		context.fillStyle = state.background_colour;
		context.fillRect(0, 0, width, height);
	}

	context.imageSmoothingQuality = "high";
	const imageScale = Math.max(10, state.image_scale || 100) / 100;
	const xScaled = width * imageScale;
	const yScaled = height * imageScale;
	const x = (width - xScaled) / 2 + (width * state.image_x) / 100;
	const y = (height - yScaled) / 2 + (height * state.image_y) / 100;
	context.drawImage(image, x, y, xScaled, yScaled);
}

function fontOf(state: ActionState, size: number): string {
	return (state.style.includes("Bold") ? "bold " : "") + (state.style.includes("Italic") ? "italic " : "") + `${size}px "${state.family}", sans-serif`;
}

function drawText(context: CanvasRenderingContext2D, state: ActionState) {
	const { width, height } = context.canvas;
	// Use height for scale to handle rectangular infobar canvases
	const scale = height / 144;
	const textSource = state.text_override || state.text;
	const size = state.size * 2 * scale;
	context.textAlign = "center";
	context.font = fontOf(state, size);
	context.fillStyle = state.colour;
	context.strokeStyle = state.stroke_colour;
	context.lineWidth = state.stroke_size * scale;
	context.textBaseline = "top";
	const x = width / 2;
	let y = height / 2 - size * textSource.split("\n").length * 0.5;
	switch (state.alignment) {
		case "top":
			y = context.lineWidth;
			break;
		case "bottom":
			y = height - size * textSource.split("\n").length - context.lineWidth;
			break;
	}
	for (const [index, line] of Object.entries(textSource.split("\n"))) {
		context.strokeText(line, x, y + size * parseInt(index));
		context.fillText(line, x, y + size * parseInt(index));
		if (state.underline) {
			const width = context.measureText(line).width;
			// Set to black for the outline, since it uses the same fill style info as the text colour.
			context.fillStyle = "black";
			context.fillRect(x - width / 2 - 3, y + size * parseInt(index) + size, width + 6, 9);
			// Reset to the user's choice of text colour.
			context.fillStyle = state.colour;
			context.fillRect(x - width / 2, y + size * parseInt(index) + size + 4, width, 3);
		}
	}
}

/** Lets the browser play an animated picture behind a canvas, or removes it. */
function setBackdrop(canvas: HTMLCanvasElement, state: ActionState | null, source: string = "") {
	let scale = Math.max(10, state?.image_scale || 100);
	// Positions are relative to the space that is left around the picture, which there must be some of to move it.
	if (Math.abs(scale - 100) < 0.2) scale = 100.2;
	const position = (offset: number) => `${50 + (offset * 100) / (100 - scale)}%`;
	Object.assign(canvas.style, {
		backgroundImage: state ? `url("${source}")` : "",
		backgroundSize: state ? `${scale}% ${scale}%` : "",
		backgroundPosition: state ? `${position(state.image_x)} ${position(state.image_y)}` : "",
		backgroundRepeat: state ? "no-repeat" : "",
		backgroundColor: state && hasBackground(state) ? state.background_colour : "",
	});
}

export function clearCanvas(canvas: HTMLCanvasElement) {
	setBackdrop(canvas, null);
	canvas.getContext("2d")?.clearRect(0, 0, canvas.width, canvas.height);
}

type RenderOptions = {
	/** The slot of the device that shows the image as well. */
	slot?: Context | null;
	showOk?: boolean;
	showAlert?: boolean;
	pressed?: boolean;
	rotation?: number;
};

/** Draws what a key looks like. `fallback` is used if the state has no image. */
export async function renderImage(
	canvas: HTMLCanvasElement,
	state: ActionState,
	fallback: string | undefined,
	{ slot = null, showOk = false, showAlert = false, pressed = false, rotation = 0 }: RenderOptions = {},
) {
	const { width, height } = canvas;
	const context = canvas.getContext("2d");
	if (!context) return;

	let picture: HTMLImageElement | undefined;
	try {
		picture = await loadImage(getImage(state.image_override ?? state.image, fallback));
	} catch (error: any) {
		if (!(error instanceof Event)) console.error(error);
		showAlert = true;
	}
	let badge: HTMLImageElement | undefined;
	if (state.image_override && state.image_overlay) {
		try {
			badge = await loadImage(getImage(state.image_overlay, undefined));
		} catch {
			console.error("Could not read the overlay of a plugin");
		}
	}
	// Another font would be used for as long as this one has not been loaded.
	const text = state.show && (state.text_override || state.text);
	if (text) await document.fonts.load(fontOf(state, 16), text).catch(() => console.error(`Could not load the font ${state.family}`));
	const symbols: HTMLImageElement[] = [];
	if (showOk) symbols.push(await loadImage("/ok.png"));
	if (showAlert) symbols.push(await loadImage("/alert.png"));

	// Only keys have displays that are fast enough. The width is different for infobars.
	const animated = picture != undefined && width == height && isAnimated(state.image_override);

	// Everything on top of the picture is drawn on its own, as it stays the same in each frame of an animation.
	const overlay = createCanvas(width, height);
	const overlayContext = overlay.getContext("2d")!;
	rotated(overlayContext, rotation, () => {
		if (badge) overlayContext.drawImage(badge, 0, 0, width, height);
		if (state.show) drawText(overlayContext, state);
		for (const symbol of symbols) overlayContext.drawImage(symbol, 0, 0, width, height);
	});

	const key = createCanvas(width, height);
	const keyContext = key.getContext("2d")!;
	rotated(keyContext, rotation, () => {
		if (picture) drawPicture(keyContext, state, picture);
	});
	keyContext.drawImage(overlay, 0, 0);

	// Make the image smaller while the button is pressed.
	const margin = pressed ? 0.1 : 0;
	const isPlaying = animated && !pressed && rotation % 360 == 0;
	const playable = animated && isStoredAnimation(state.image_override!) ? encodeURI(getWebserverUrl(state.image_override!)) : picture?.src;
	setBackdrop(canvas, isPlaying ? state : null, playable);
	context.clearRect(0, 0, width, height);
	context.drawImage(isPlaying ? overlay : key, width * margin, height * margin, width * (1 - margin * 2), height * (1 - margin * 2));

	// Timers must not be used here, as they are slowed down while the window is hidden.
	if (slot) {
		// Animations are played by the backend for the same reason. It shows the image until then.
		const animation = animated
			? {
					source: state.image_override,
					overlay: badge || text || symbols.length ? overlay.toDataURL() : null,
					background: state.background_colour,
					scale: Math.max(10, state.image_scale || 100),
					x: state.image_x,
					y: state.image_y,
					rotation,
					pressed,
				}
			: null;
		const image = isPlaying ? key : canvas;
		// Waiting keeps the order, as simultaneous requests may overtake each other.
		await invoke("update_image", { context: slot, image: image.toDataURL("image/jpeg"), animation, temporary: pressed || showOk || showAlert });
	}
}

const MIN_PICTURE_SIZE = 288;
/** Larger than any key, so that pictures are still sharp if only a part of them is shown. */
const MAX_PICTURE_SIZE = 576;

/** Prepares a picture that does not move to be used for a key. */
export async function resizeImage(source: string): Promise<string | undefined> {
	const image = await loadImage(source).catch(() => {
		throw new Error("the file is damaged or has an unknown format");
	});

	const size = Math.max(MIN_PICTURE_SIZE, Math.min(MAX_PICTURE_SIZE, Math.max(image.width, image.height)));
	const canvas = createCanvas(size, size);
	const context = canvas.getContext("2d");
	if (!context) return;

	let xOffset = 0,
		yOffset = 0;
	let xScaled = canvas.width,
		yScaled = canvas.height;
	if (image.width > image.height) {
		const ratio = image.height / image.width;
		yScaled = canvas.height * ratio;
		yOffset = (canvas.height - yScaled) / 2;
	} else if (image.width < image.height) {
		const ratio = image.width / image.height;
		xScaled = canvas.width * ratio;
		xOffset = (canvas.width - xScaled) / 2;
	}

	context.imageSmoothingQuality = "high";
	context.clearRect(0, 0, canvas.width, canvas.height);
	context.drawImage(image, xOffset, yOffset, xScaled, yScaled);

	return canvas.toDataURL();
}
