/** Two reference clips for the clone looks pass: 0.5 s of a 220 Hz tone,
 *  wrapped by the room's own `wrap_wav`, one 24 kHz mono (accepted) and one
 *  44.1 kHz (the page's own "not 24 kHz"). */
import { writeFileSync } from "node:fs"
import { wrap_wav } from "../../web/apps/play/speech.js"
const HERE = new URL("./", import.meta.url).pathname
const tone = (secs, rate) => {
	const n = Math.round(secs * rate)
	const pcm = new Uint8Array(n * 2)
	const dv = new DataView(pcm.buffer)
	for (let i = 0; i < n; i++)
		dv.setInt16(i * 2, Math.round(3000 * Math.sin((2 * Math.PI * 220 * i) / rate)), true)
	return wrap_wav(pcm, { sample_rate: rate })
}
writeFileSync(`${HERE}ref-24k.wav`, tone(0.48, 24000))
writeFileSync(`${HERE}ref-44100.wav`, tone(0.5, 44100))
console.log("wrote ref-24k.wav and ref-44100.wav")
