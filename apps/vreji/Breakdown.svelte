<script>
    import { Link } from "@deps/routing";
    import PassedSince from "@comps/PassedSince.svelte";

    /** Entries of [name, [last_time_secs, count, byAction, byOther]] */
    export let entries = [];
    /** Query param linking to the details page: "ip" or "user" */
    export let filter = "ip";
    /** Label of the secondary dimension: "Users" or "Ips" */
    export let other = "Users";

    $: other_filter = filter === "ip" ? "user" : "ip";

    const by_count_desc = (a, b) => b[1] - a[1];
</script>

{#each entries as [name, [last_time, count, actions, others]]}
    <details class="breakdown">
        <summary>
            <span>{name}</span>
            <slot name="badge" entry={name} />
            <span class="spacer" />
            {count} · <PassedSince epoch_seconds={last_time} />
        </summary>

        <slot name="extra" entry={name} />

        <details>
            <summary>{other} {Object.keys(others).length}</summary>
            <table>
                {#each Object.entries(others).sort(by_count_desc) as [o, n]}
                    <tr>
                        <td>
                            <Link to="/app/details?{other_filter}={encodeURIComponent(o)}">{o}</Link>
                        </td>
                        <td>{n}</td>
                    </tr>
                {/each}
            </table>
        </details>
        <details>
            <summary>Actions {Object.keys(actions).length}</summary>
            <table>
                {#each Object.entries(actions).sort(by_count_desc) as [action, n]}
                    <tr>
                        <td><Link to="/app/details?key={action}">{action}</Link></td>
                        <td>{n}</td>
                    </tr>
                {/each}
            </table>
        </details>
        <Link to="/app/details?{filter}={encodeURIComponent(name)}">
            <button class="details-button">Details</button>
        </Link>
    </details>
{:else}
    <p class="loading">No records yet.</p>
{/each}
