<script>
    import Stats from "./Stats.svelte";
    import Feed from "./Feed.svelte";
    import Error from "./Error.svelte";
    import { actions } from "./store";

    let query = Object.fromEntries(new URLSearchParams(window.location.search));
</script>

<h1 class="service-title">Details</h1>

<div class="filters">
    {#each Object.entries(query) as [k, v]}
        <span class="filter"><b>{k}</b>: {v}</span>
    {:else}
        <span class="filter">No filters, showing everything.</span>
    {/each}
</div>

<h2>Total</h2>
<Stats query={{ total: true, ...query }} />
{#await actions.services() then services}
    {#each services as service}
        <h2>{service}</h2>
        <Stats query={{ total: true, ...query, key: `${service}%` }} />
    {/each}
{:catch err}
    <Error {err}>Couldn't load services: </Error>
{/await}

<h2>Activity</h2>
<Feed filter={query} />
