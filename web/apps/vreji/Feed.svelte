<script>
    import { Link } from "@deps/routing";
    import PassedSince from "@comps/PassedSince.svelte";
    import Error from "./Error.svelte";
    import { actions, refresh } from "./store";

    /** {ip?, user?, id?, key?} filters; key is matched client-side */
    export let filter = {};

    $: records = load(filter, $refresh);
    function load({ key, ...f }, _) {
        return actions.records({ ...f, limit: 200 }).then((records) => {
            if (!key) return records;
            // /anything has no key filter, match the wildcard client-side
            const prefix = key.replace(/%/g, "");
            return records.filter((r) => r.key.startsWith(prefix));
        });
    }
</script>

{#await records}
    <p class="loading">Loading...</p>
{:then records}
    {#if records.length}
        <table class="feed">
            <thead>
                <tr>
                    <th>When</th>
                    <th>Action</th>
                    <th>IP</th>
                    <th>User</th>
                    <th>Id</th>
                </tr>
            </thead>
            <tbody>
                {#each records as r}
                    <tr>
                        <td><PassedSince epoch_seconds={r.time} /></td>
                        <td>
                            <Link to="/app/details?key={r.key}">{r.key}</Link>
                        </td>
                        <td>
                            <Link to="/app/details?ip={r.ip}">{r.ip}</Link>
                        </td>
                        <td>
                            {#if r.user}
                                <Link to="/app/details?user={encodeURIComponent(r.user)}">{r.user}</Link>
                            {/if}
                        </td>
                        <td>
                            {#if r.id}
                                <Link to="/app/details?id={r.id}">{r.id}</Link>
                            {/if}
                        </td>
                    </tr>
                {/each}
            </tbody>
        </table>
    {:else}
        <p class="loading">No matching records.</p>
    {/if}
{:catch err}
    <Error {err}>Couldn't load activity: </Error>
{/await}
