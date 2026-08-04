// Waits until the e2e stack (nginx + services behind it) answers HTTP.
// Any status code counts as "up" — we only care that the wire responds.
const base = process.env.E2E_BASE
const deadline = Date.now() + 15000
while (Date.now() < deadline) {
	try {
		await fetch(`${base}/login`)
		process.exit(0)
	} catch {}
	await new Promise((r) => setTimeout(r, 200))
}
console.error(`stack at ${base} didn't come up in 15s`)
process.exit(1)
