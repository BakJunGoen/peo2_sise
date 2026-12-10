// 앱 아이콘 원본(PNG 1024x1024)을 코드로 생성한다. `npx tauri icon tools/icon/icon-source.png`로 각 크기를 만든다.
// 외부 이미지 의존 없이 재현 가능하게 두기 위한 스크립트.
import { writeFileSync, mkdirSync } from "node:fs";
import { deflateSync } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const SIZE = 1024;
const here = dirname(fileURLToPath(import.meta.url));

function crc32(buf) {
  let c, crc = 0xffffffff;
  for (let n = 0; n < buf.length; n++) {
    c = (crc ^ buf[n]) & 0xff;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crc = (crc >>> 8) ^ c;
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}

const raw = Buffer.alloc((SIZE * 4 + 1) * SIZE);
const cx = SIZE / 2, cy = SIZE / 2;
for (let y = 0; y < SIZE; y++) {
  raw[y * (SIZE * 4 + 1)] = 0;
  for (let x = 0; x < SIZE; x++) {
    const i = y * (SIZE * 4 + 1) + 1 + x * 4;
    // 둥근 사각형 마스크
    const r = 180, m = 40;
    const dx = Math.max(m + r - x, 0, x - (SIZE - m - r));
    const dy = Math.max(m + r - y, 0, y - (SIZE - m - r));
    const inside = dx * dx + dy * dy <= r * r;
    if (!inside) { raw[i + 3] = 0; continue; }
    // 배경: 어두운 남색 그라데이션
    const t = y / SIZE;
    let R = 18 + 20 * t, G = 20 + 14 * t, B = 38 + 30 * t;
    // 금색 링
    const d = Math.hypot(x - cx, y - cy);
    if (d > 300 && d < 360) { R = 214; G = 168; B = 72; }
    // 가운데 마름모 (오브)
    const md = Math.abs(x - cx) + Math.abs(y - cy);
    if (md < 210) {
      const s = 1 - md / 210;
      R = 120 + 120 * s; G = 60 + 80 * s; B = 200 + 40 * s;
    }
    raw[i] = Math.min(255, R); raw[i + 1] = Math.min(255, G); raw[i + 2] = Math.min(255, B); raw[i + 3] = 255;
  }
}

const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(SIZE, 0);
ihdr.writeUInt32BE(SIZE, 4);
ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk("IHDR", ihdr),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);
const out = join(here, "icon-source.png");
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, png);
console.log("wrote", out);
