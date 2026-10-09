/** gen two more probe images: an ultra-wide panorama and a square. */
import { deflateSync } from "node:zlib"
import { writeFileSync } from "node:fs"

function png(path, w, h, [r, g, b]) {
	const raw = Buffer.alloc((w * 3 + 1) * h)
	for (let y = 0; y < h; y++) {
		raw[y * (w * 3 + 1)] = 0
		for (let x = 0; x < w; x++) {
			const o = y * (w * 3 + 1) + 1 + x * 3
			raw[o] = r; raw[o + 1] = g; raw[o + 2] = b
		}
	}
	const chunk = (type, data) => {
		const len = Buffer.alloc(4); len.writeUInt32BE(data.length)
		const body = Buffer.concat([Buffer.from(type), data])
		const crcTable = []
		for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; crcTable[n] = c >>> 0 }
		let c = 0xffffffff
		for (const byte of body) c = crcTable[(c ^ byte) & 0xff] ^ (c >>> 8)
		const crc = Buffer.alloc(4); crc.writeUInt32BE((c ^ 0xffffffff) >>> 0)
		return Buffer.concat([len, body, crc])
	}
	const ihdr = Buffer.alloc(13)
	ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2
	writeFileSync(path, Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0)),
	]))
}
png(new URL("./img/panorama.png", import.meta.url).pathname, 3000, 562, [60, 90, 130])
png(new URL("./img/square.png", import.meta.url).pathname, 1000, 1000, [130, 90, 60])
console.log("wrote img/panorama.png (3000x562) and img/square.png (1000x1000)")
