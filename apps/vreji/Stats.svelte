<script>
    import Chart from "@comps/Chart.svelte";
    import Error from "./Error.svelte";
    import { actions, period, limit, refresh } from "./store";
    export let query = {};

    function load(period, limit, _refresh) {
        return actions.stats_data({ ...query, period, limit });
    }

    $: data = load($period, $limit, $refresh);
</script>

{#await data}
    <p class="loading">Loading...</p>
{:then data}
    {#if data.datasets.length}
        <Chart {data} />
    {:else}
        <p class="loading">No records in this period.</p>
    {/if}
{:catch err}
    <Error {err}>Couldn't load stats: </Error>
{/await}
