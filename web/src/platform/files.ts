/**
 * The desktop app passes file system paths between the renderer and the main
 * process. In the browser a picked file becomes a `blob:` URL, kept here with
 * its File so later calls (crop, upload) can read it back by that "path".
 */
const files = new Map<string, File>();

export interface OpenDialogFilter {
  name: string;
  extensions: string[];
}

export interface OpenDialogOptions {
  properties?: string[];
  filters?: OpenDialogFilter[];
}

export interface OpenDialogResult {
  canceled: boolean;
  filePaths: string[];
}

const register = (file: File) => {
  const path = URL.createObjectURL(file);
  files.set(path, file);
  return path;
};

export const getPickedFile = (path: string) => files.get(path) ?? null;

export const releasePickedFile = (path: string) => {
  if (!files.delete(path)) return;
  URL.revokeObjectURL(path);
};

export const pickImageFromUrl = async (url: string) => {
  const response = await fetch(url);
  if (!response.ok) throw new Error("image-not-found");
  const blob = await response.blob();
  const extension = blob.type.split("/")[1] ?? "png";
  return register(
    new File([blob], `artwork.${extension}`, { type: blob.type })
  );
};

export const pickRasterizedImage = async (url: string, size: number) => {
  const response = await fetch(url);
  if (!response.ok) throw new Error("image-not-found");
  const source = URL.createObjectURL(await response.blob());
  try {
    const image = new Image();
    image.src = source;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("canvas-unavailable");
    context.imageSmoothingEnabled = false;
    context.drawImage(image, 0, 0, size, size);
    const blob = await new Promise<Blob | null>((resolve) =>
      canvas.toBlob(resolve, "image/png")
    );
    if (!blob) throw new Error("image-process-failure");
    return register(new File([blob], "pixel.png", { type: "image/png" }));
  } finally {
    URL.revokeObjectURL(source);
  }
};

/** Opens the browser file picker. Folders cannot be picked. */
export const showOpenDialog = (
  options: OpenDialogOptions = {}
): Promise<OpenDialogResult> =>
  new Promise((resolve) => {
    if (options.properties?.includes("openDirectory")) {
      resolve({ canceled: true, filePaths: [] });
      return;
    }
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = Boolean(options.properties?.includes("multiSelections"));
    const extensions = (options.filters ?? [])
      .flatMap((filter) => filter.extensions)
      .filter((extension) => extension !== "*");
    if (extensions.length > 0) {
      input.accept = extensions.map((extension) => `.${extension}`).join(",");
    }
    let settled = false;
    const finish = (result: OpenDialogResult) => {
      if (settled) return;
      settled = true;
      resolve(result);
    };
    input.addEventListener("change", () => {
      const picked = Array.from(input.files ?? []).map(register);
      finish({ canceled: picked.length === 0, filePaths: picked });
    });
    input.addEventListener("cancel", () =>
      finish({ canceled: true, filePaths: [] })
    );
    input.click();
  });

const readHeader = async (file: Blob, length: number) =>
  new Uint8Array(await file.slice(0, length).arrayBuffer());

const startsWith = (bytes: Uint8Array, signature: number[], offset = 0) =>
  signature.every((value, index) => bytes[offset + index] === value);

const includesAscii = (bytes: Uint8Array, text: string) => {
  const needle = Array.from(text, (char) => char.charCodeAt(0));
  for (let index = 0; index <= bytes.length - needle.length; index++) {
    if (startsWith(bytes, needle, index)) return true;
  }
  return false;
};

/** Sniffs the type and whether the image is animated (GIF, APNG, WebP). */
export const getImageMetadata = async (
  path: string
): Promise<{ mimeType: string | null; isAnimated: boolean }> => {
  const file = getPickedFile(path);
  if (!file) return { mimeType: null, isAnimated: false };
  const bytes = await readHeader(file, 512 * 1024);

  if (startsWith(bytes, [0x47, 0x49, 0x46])) {
    // More than one image descriptor after the header means frames.
    let frames = 0;
    for (let index = 0; index < bytes.length && frames < 2; index++) {
      if (bytes[index] === 0x21 && bytes[index + 1] === 0xf9) frames++;
    }
    return { mimeType: "image/gif", isAnimated: frames > 1 };
  }
  if (startsWith(bytes, [0x89, 0x50, 0x4e, 0x47])) {
    return { mimeType: "image/png", isAnimated: includesAscii(bytes, "acTL") };
  }
  if (
    startsWith(bytes, [0x52, 0x49, 0x46, 0x46]) &&
    startsWith(bytes, [0x57, 0x45, 0x42, 0x50], 8)
  ) {
    return { mimeType: "image/webp", isAnimated: includesAscii(bytes, "ANIM") };
  }
  if (startsWith(bytes, [0xff, 0xd8, 0xff])) {
    return { mimeType: "image/jpeg", isAnimated: false };
  }
  return { mimeType: file.type || null, isAnimated: false };
};

export interface CropParams {
  left: number;
  top: number;
  width: number;
  height: number;
  outputWidth?: number;
  outputHeight?: number;
  /** Clockwise rotation applied before cropping (0, 90, 180 or 270). */
  rotation?: number;
}

/** Draws the image turned clockwise, so crops run in the rotated space. */
const rotateBitmap = (bitmap: ImageBitmap, rotation: number) => {
  const quarterTurn = rotation === 90 || rotation === 270;
  const canvas = document.createElement("canvas");
  canvas.width = quarterTurn ? bitmap.height : bitmap.width;
  canvas.height = quarterTurn ? bitmap.width : bitmap.height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("canvas-unavailable");
  context.translate(canvas.width / 2, canvas.height / 2);
  context.rotate((rotation * Math.PI) / 180);
  context.drawImage(bitmap, -bitmap.width / 2, -bitmap.height / 2);
  return canvas;
};

/**
 * Crops a picked image on a canvas. Animated images lose their animation:
 * the desktop app keeps it with sharp, which has no browser equivalent here.
 */
export const cropImage = async (
  path: string,
  params: CropParams,
  outputType = "image/png"
): Promise<string> => {
  const file = getPickedFile(path);
  if (!file) throw new Error("image-not-found");
  const bitmap = await createImageBitmap(file);
  const rotation = (((params.rotation ?? 0) % 360) + 360) % 360;
  const source = rotation === 0 ? bitmap : rotateBitmap(bitmap, rotation);
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(params.outputWidth ?? params.width));
  canvas.height = Math.max(1, Math.round(params.outputHeight ?? params.height));
  const context = canvas.getContext("2d");
  if (!context) throw new Error("canvas-unavailable");
  context.drawImage(
    source,
    params.left,
    params.top,
    params.width,
    params.height,
    0,
    0,
    canvas.width,
    canvas.height
  );
  bitmap.close();
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, outputType, 0.92)
  );
  if (!blob) throw new Error("image-process-failure");
  const extension = outputType.split("/")[1] ?? "png";
  return register(
    new File([blob], `cropped.${extension}`, { type: blob.type })
  );
};
