// Builds Vijver's app icon from assets/app/icon.svg (the ripple, as on the site):
// assets/app/vijver.ico for the exe (build.rs embeds it) and package/logo.png for the
// sparse package. Needs sharp, which the site already installs:
//
//   node scripts/app-icon.mjs            (from native\, after `npm install` in site\)

import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const native = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
const sharp = createRequire(path.join(native, "..", "site", "package.json"))("sharp");
const svg = fs.readFileSync(path.join(native, "assets", "app", "icon.svg"));
const png = (size) => sharp(svg, { density: Math.max(72, (size / 64) * 72 * 2) }).resize(size, size).png().toBuffer();

// An .ico of PNG images: a 6-byte header, a 16-byte entry per image, then the images.
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const images = await Promise.all(sizes.map(png));
const header = Buffer.alloc(6 + 16 * sizes.length);
header.writeUInt16LE(0, 0);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(sizes.length, 4);
let offset = header.length;
sizes.forEach((size, i) => {
    const e = 6 + 16 * i;
    header.writeUInt8(size === 256 ? 0 : size, e);
    header.writeUInt8(size === 256 ? 0 : size, e + 1);
    header.writeUInt16LE(1, e + 4);
    header.writeUInt16LE(32, e + 6);
    header.writeUInt32LE(images[i].length, e + 8);
    header.writeUInt32LE(offset, e + 12);
    offset += images[i].length;
});
fs.writeFileSync(path.join(native, "assets", "app", "vijver.ico"), Buffer.concat([header, ...images]));
fs.writeFileSync(path.join(native, "package", "logo.png"), await png(256));
console.log(`vijver.ico (${sizes.join(", ")} px) and package/logo.png (256 px)`);
