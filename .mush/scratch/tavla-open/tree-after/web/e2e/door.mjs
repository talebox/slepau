/**
 * The door, in the harness's hands: airplane mode as a scenario step, not a
 * mock (docs/app_testing.md).
 *
 * The stack's ports are fixed, so "the node goes dark" = stop nginx and "it
 * returns" = start it again. The services behind it keep running with their
 * DBs warm; a client sees exactly what a phone leaving wifi sees — connection
 * refused — mid-session, against state it already holds.
 *
 * `test app` (scripts/test.nu) exports `E2E_STACK_DIR`; nginx is addressed by
 * the same pid file `stack up` starts it with. `stack pause-door` /
 * `stack resume-door` are the same moves for a human at a shell.
 */
import { readFileSync } from "node:fs"
import { execFileSync, spawn } from "node:child_process"
import { join } from "node:path"

const DIR = process.env.E2E_STACK_DIR
const BASE = process.env.E2E_BASE || "http://chunk.localhost:8123"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const master_pid = () =>
	parseInt(readFileSync(join(DIR, "logs/nginx.pid"), "utf8").trim(), 10)

/** Does the door answer at all? Any status counts — only the wire matters. */
const answers = async () => {
	try {
		await fetch(`${BASE}/login`, { signal: AbortSignal.timeout(2000) })
		return true
	} catch {
		return false
	}
}

/** Stops nginx and waits until the port actually refuses. */
export const door_dark = async () => {
	if (!DIR) throw new Error("E2E_STACK_DIR must point at the stack's home")
	process.kill(master_pid(), "SIGTERM")
	const deadline = Date.now() + 10000
	while (Date.now() < deadline) {
		if (!(await answers())) return
		await sleep(100)
	}
	throw new Error("the door would not go dark")
}

/** Starts nginx again and waits until it answers. */
export const door_returns = async () => {
	if (!DIR) throw new Error("E2E_STACK_DIR must point at the stack's home")
	spawn("nginx", ["-p", DIR, "-c", "nginx.conf", "-g", "pid logs/nginx.pid;"], {
		stdio: "ignore",
		detached: true,
	}).unref()
	const deadline = Date.now() + 10000
	while (Date.now() < deadline) {
		if (await answers()) return
		await sleep(100)
	}
	throw new Error("the door did not come back")
}

/**
 * The *silent* failure: nginx is frozen (SIGSTOP), not stopped. Open
 * connections stay open and say nothing — no FIN, no RST — and new TCP
 * connects still complete into the kernel's backlog and then hang. This is
 * what a phone walking out of wifi range sees mid-session, and it exercises
 * seams a refused port never can: replies that latch, handshakes that never
 * finish. Workers first, then the master, so nothing respawns anything.
 */
export const door_stalled = async () => {
	if (!DIR) throw new Error("E2E_STACK_DIR must point at the stack's home")
	const pid = master_pid()
	try {
		execFileSync("pkill", ["-STOP", "-P", String(pid)])
	} catch {} // no workers is fine
	process.kill(pid, "SIGSTOP")
}

/** …and the signal comes back. */
export const door_wakes = async () => {
	if (!DIR) throw new Error("E2E_STACK_DIR must point at the stack's home")
	const pid = master_pid()
	process.kill(pid, "SIGCONT")
	try {
		execFileSync("pkill", ["-CONT", "-P", String(pid)])
	} catch {}
	const deadline = Date.now() + 10000
	while (Date.now() < deadline) {
		if (await answers()) return
		await sleep(100)
	}
	throw new Error("the door did not wake")
}
