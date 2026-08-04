<script>
    import { Link } from "@deps/routing";
    import Stats from "./Stats.svelte";
    import Error from "./Error.svelte";
    import { actions } from "./store";
</script>

<h1 class="service-title">Dash</h1>
<h2>Total</h2>
<Stats query={{ total: true }} />
{#await actions.services() then services}
    {#each services as service}
        <h2><Link to={service}>{service}</Link></h2>
        <Stats query={{ key: `${service}%`, total: true }} />
    {/each}
{:catch err}
    <Error {err}>Couldn't load services: </Error>
{/await}
