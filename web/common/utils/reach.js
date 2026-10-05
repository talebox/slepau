/**
 * **Which reachability state a box is in, read from the record's `at`.**
 *
 * `@utils/hosts` answers a *different* question — what shape this box's doors
 * take, one origin or a subdomain per app — and answers it from the hostname
 * the browser happens to be on. Whether a family can dial this box from
 * outside the house is a fact about the record, so it is read from the
 * addresses the record lists and nowhere else.
 *
 * The reading is a reading, not a probe: an address is "at home" when it
 * names a machine only your own network knows (a private or loopback IP,
 * `localhost`, a bare name, `.local`), and "from the internet" otherwise. A
 * box that lists both is reachable from the internet — the wider road is the
 * answer that matters. Address-less is its own state, and is said.
 */

const IPV4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;

/**
 * The authority of one record address — `host:port` kept, scheme and path
 * dropped, lowercased. `at` entries are `http://…`, `host:port` or a name.
 */
export function host_of(addr) {
	const raw = String(addr ?? "").trim();
	if (!raw) return "";
	try {
		// A bare `host:port` is a URL once it is given a scheme.
		return new URL(raw.includes("://") ? raw : `http://${raw}`).host.toLowerCase();
	} catch {
		return raw.toLowerCase();
	}
}

/** One host without its port, brackets left on an IPv6 literal. */
const bare_host = (host) => {
	if (host.startsWith("[")) {
		const end = host.indexOf("]");
		return end >= 0 ? host.slice(0, end + 1) : host;
	}
	const colon = host.lastIndexOf(":");
	return colon > 0 ? host.slice(0, colon) : host;
};

const private_v4 = (host) => {
	const [a, b] = host.split(".").map(Number);
	if (a === 127 || a === 10 || a === 0) return true;
	if (a === 192 && b === 168) return true;
	if (a === 172 && b >= 16 && b <= 31) return true;
	if (a === 169 && b === 254) return true; // link-local
	if (a === 100 && b >= 64 && b <= 127) return true; // carrier-grade NAT
	return false;
};

const private_v6 = (host) => {
	const h = host.replace(/^\[|\]$/g, "");
	if (h === "::1") return true;
	if (/^f[cd][0-9a-f]{2}:/i.test(h)) return true; // unique local
	if (/^fe[89ab][0-9a-f]:/i.test(h)) return true; // link-local
	// A v4-mapped address is as private as the v4 it carries.
	return h.startsWith("::ffff:") && private_v4(h.slice(7));
};

/** Is one record address one only this box's own network can dial? */
export function at_home(addr) {
	const host = bare_host(host_of(addr)).replace(/^\[|\]$/g, "");
	if (!host) return true; // an address that names nothing dials nowhere
	if (host === "localhost" || host.endsWith(".localhost")) return true;
	if (host.endsWith(".local")) return true; // mDNS, the house's own names
	if (IPV4.test(host)) return private_v4(host);
	if (host.includes(":")) return private_v6(host);
	// A bare name (no dot) is this network's; a dotted one is a public domain.
	return !host.includes(".");
}

/** "home" | "internet" | "none" — the state the record's addresses put a box in. */
export function reach_of(addrs = []) {
	const list = (addrs ?? []).map((a) => String(a ?? "").trim()).filter(Boolean);
	if (!list.length) return "none";
	return list.every(at_home) ? "home" : "internet";
}

/**
 * The addresses the record lists for *this* box — its own node row, or the
 * only row a one-box record has (there is nothing to mark `is_me` on). The
 * one reader of where the line's addresses come from, so a second screen
 * cannot invent its own opinion about where this box lives.
 */
export function my_addrs(doc) {
	const me = doc?.nodes?.find((n) => n.is_me) ?? doc?.nodes?.[0];
	return me?.addrs ?? [];
}

/** The one honest line, with the address that answers it. */
export function reach_line(addrs = []) {
	const list = (addrs ?? []).map((a) => String(a ?? "").trim()).filter(Boolean);
	const first = list[0] ? ` — ${list[0]}` : "";
	switch (reach_of(list)) {
		case "internet":
			return `Reachable from the internet${first}.`;
		case "home":
			return `Reachable at home only${first}.`;
		default:
			return "No address yet — nobody dials it; it dials out.";
	}
}
