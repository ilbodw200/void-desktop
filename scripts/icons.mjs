import { mkdirSync, writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';

const size = 128;
const stride = size * 4 + 1;
const image = Buffer.alloc(size * stride);
for (let y = 0; y < size; y++) {
  for (let x = 0; x < size; x++) {
    const radius = Math.hypot(x - 63.5, y - 63.5);
    const outer = Math.min(1, Math.max(0, 40.5 - radius));
    const inner = Math.min(1, Math.max(0, radius - 34.5));
    const index = y * stride + 1 + x * 4;
    image.set([211, 239, 174, Math.round(255 * outer * inner)], index);
  }
}

function chunk(name, data) {
  const block = Buffer.alloc(data.length + 12);
  block.writeUInt32BE(data.length, 0);
  block.write(name, 4);
  data.copy(block, 8);
  let crc = -1;
  for (const byte of block.subarray(4, -4)) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
  }
  block.writeUInt32BE((~crc) >>> 0, block.length - 4);
  return block;
}

const metadata = Buffer.alloc(13);
metadata.writeUInt32BE(size, 0);
metadata.writeUInt32BE(size, 4);
metadata.set([8, 6], 8);
const png = Buffer.concat([
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
  chunk('IHDR', metadata), chunk('IDAT', deflateSync(image)), chunk('IEND', Buffer.alloc(0)),
]);
const ico = Buffer.alloc(22);
ico.writeUInt16LE(1, 2);
ico.writeUInt16LE(1, 4);
ico.set([size, size], 6);
ico.writeUInt16LE(1, 10);
ico.writeUInt16LE(32, 12);
ico.writeUInt32LE(png.length, 14);
ico.writeUInt32LE(22, 18);
const directory = new URL('../src-tauri/icons/', import.meta.url);
mkdirSync(directory, { recursive: true });
writeFileSync(new URL('icon.png', directory), png);
writeFileSync(new URL('icon.ico', directory), Buffer.concat([ico, png]));
