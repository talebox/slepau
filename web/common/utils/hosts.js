// Sets global HOST var (so Svelte can use it), as well as going through document replacing all appropriate links.

let url = new URL(window.location.origin);

// Which shape are this box's doors? The hosted shape is `talebox.<tld>`
// with one subdomain per app (`chunk.talebox.<tld>`) — so after stripping
// an app's own subdomain, the host must *start* with `talebox.`. Anything
// else — localhost, an IP, or a plain name like `home.talebox.dev` — is one
// origin whose door routes every app by path, and guessing subdomains there
// hands out hostnames that don't resolve.
const bare = url.hostname.replace(
	/^(samn|chunk|kurji|auth|gibos|vreji|lasna|zarci|tavla|rilti)\./,
	"",
);
globalThis.URL_IS_LOCAL = !bare.startsWith("talebox.");

// Guess hostnames based on location.
function make_app(v, href) {
	let url = new URL(window.location.origin);
	
	if (globalThis.URL_IS_LOCAL) {
		url.pathname = "/" + (v === "talebox" ? "" : v);
	} else {
		// Match specific app names
		url.hostname = url.hostname.replace(/^(samn|chunk|kurji|auth|gibos|vreji|lasna|zarci|tavla|rilti)\./, "");
		if (v !== 'talebox') {
			url.hostname = v + "." + url.hostname;
		}

		// url.hostname = url.hostname.replace(/.*(?=talebox\.\w+$)/, v === "talebox" ? "" : v + ".")
	}

	if (href) {
		let url_in = new URL(href);
		if (url_in.pathname !== "/"){
			url.pathname += url.pathname.endsWith("/") ? url_in.pathname.replace(/^\//, "") : url_in.pathname;
		}
			
		url.search = url_in.search;
		url.hash = url_in.hash;
	}
	return url
}

globalThis.HOSTS = {
	talebox: make_app("talebox"),
	auth: make_app("auth"),
	chunk: make_app("chunk"),
	kurji: make_app("kurji"),
	tavla: make_app("tavla"),
	// vreji has a door like the rest of them. It was missing here, so anything
	// asking HOSTS for it (the gear machine) fell back to a path-shaped link,
	// which is only right on the front door and 404s from any other origin.
	vreji: make_app("vreji"),
	rilti: make_app("rilti"),
};

Object.entries(globalThis.HOSTS).forEach(([k, v]) => {
	document.querySelectorAll(`a#${k}`).forEach((el) => {
		el.href = make_app(`${k}`, el.href).href;
	})
})


