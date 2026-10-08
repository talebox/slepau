// Waits until the e2e stack (nginx + the services behind it) answers HTTP.
//
// nginx answers `/login` from the web dist whether or not any service is up,
// so the front page alone is not readiness: a suite that posted right after
// it sailed straight into nginx's 502 while auth was still binding (the
// family cut made auth's boot read its pool and record before it listens,
// which widened the window). So ask one door per service through nginx and
// treat nginx's "no upstream" answers (502/504) as not-up. Any other status
// — 200, 302, 401, 403 — is a service that answered, which is the question.
const base = process.env.E2E_BASE
const doors = ["/login", "/auth/user", "/chunk/search/probe", "/kurji/"]
const deadline = Date.now() + 20000

async function answered(path) {
	try {
		const r = await fetch(`${base}${path}`)
		return r.status !== 502 && r.status !== 504
	} catch {
		return false
	}
}

while (Date.now() < deadline) {
	const all = await Promise.all(doors.map(answered))
	if (all.every(Boolean)) process.exit(0)
	await new Promise((r) => setTimeout(r, 200))
}
console.error(`stack at ${base} didn't answer every door in 20s`)
process.exit(1)
