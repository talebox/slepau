<script>
    import { actions, refresh } from "./store";
    import Breakdown from "./Breakdown.svelte";
    import Error from "./Error.svelte";

    $: users = load($refresh);
    function load(_) {
        return actions.users();
    }
</script>

{#await users}
    <p class="loading">Loading...</p>
{:then entries}
    <Breakdown {entries} filter="user" other="Ips" />
{:catch err}
    <Error {err}>Couldn't load users: </Error>
{/await}
