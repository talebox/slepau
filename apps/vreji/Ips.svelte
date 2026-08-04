<script lang="js">
    import { actions, refresh } from "./store";
    import { fetchE } from "@utils/network";
    import Breakdown from "./Breakdown.svelte";
    import Error from "./Error.svelte";
    import states from "@utils/states";

    $: ips = load($refresh);
    function load(_) {
        return actions.ips();
    }

    // --- Geolocation (optional, needs an ipgeolocation.io token) ---
    let ipg_token = localStorage.getItem("ipg_token") || "";
    $: localStorage.setItem("ipg_token", ipg_token);

    let ipg_cache = JSON.parse(localStorage.getItem("ipg_cache") || "{}");
    $: localStorage.setItem("ipg_cache", JSON.stringify(ipg_cache));

    let geo_errors = {};

    // Only public routable v4 addresses can be geolocated
    // (0.0.0.0 is what IPv6 clients aggregate into, see `ip_to_u32`).
    const is_public = (ip) =>
        !/^(0\.|10\.|127\.|169\.254\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(
            ip,
        );

    async function fetch_geo(ip) {
        try {
            const v = await fetchE(
                `https://api.ipgeolocation.io/ipgeo?apiKey=${ipg_token}&ip=${ip}`,
            ).then((v) => v.json());
            ipg_cache = { ...ipg_cache, [ip]: v };
            geo_errors = { ...geo_errors, [ip]: undefined };
        } catch (err) {
            geo_errors = { ...geo_errors, [ip]: String(err) };
        }
    }
    // Sequential on purpose: the free tier rate-limits parallel requests
    async function fetch_all(entries) {
        for (const [ip] of entries) {
            if (is_public(ip) && !ipg_cache[ip]) await fetch_geo(ip);
        }
    }
</script>

<details class="geo-settings">
    <summary>Geolocation</summary>
    <input bind:value={ipg_token} placeholder="ipgeolocation.io API token..." />
    {#await ips then entries}
        <button on:click={() => fetch_all(entries)}>Locate all public IPs</button>
    {/await}
</details>

{#await ips}
    <p class="loading">Loading...</p>
{:then entries}
    <Breakdown {entries} filter="ip" other="Users">
        <span slot="badge" let:entry>
            {#if ipg_cache[entry]}
                <img
                    src={ipg_cache[entry].country_flag}
                    alt="{ipg_cache[entry].country_name} flag"
                    class="flag"
                />
            {/if}
        </span>
        <svelte:fragment slot="extra" let:entry>
            <details>
                <summary>
                    Location
                    {#if ipg_cache[entry]}
                        {ipg_cache[entry].city}, {states[
                            ipg_cache[entry].state_prov
                        ] || ipg_cache[entry].state_prov}, {ipg_cache[entry]
                            .country_code2}
                    {:else if !is_public(entry)}
                        (private address)
                    {/if}
                </summary>
                {#if is_public(entry)}
                    <button on:click={() => fetch_geo(entry)}>
                        {ipg_cache[entry] ? "Refetch" : "Fetch"}
                    </button>
                {/if}
                {#if geo_errors[entry]}
                    <p class="error">{geo_errors[entry]}</p>
                {/if}
                {#if ipg_cache[entry]}
                    <pre>{JSON.stringify(ipg_cache[entry], undefined, 2)}</pre>
                {/if}
            </details>
        </svelte:fragment>
    </Breakdown>
{:catch err}
    <Error {err}>Couldn't load IPs: </Error>
{/await}
