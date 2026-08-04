<script>
    /** A fetchE rejection: "<status> <body>" */
    export let err = "";

    $: status = Number(String(err).split(" ")[0]);
</script>

<p class="error">
    <slot />{err}
    {#if status === 401 || status === 403}
        — <a href="/login?path={window.location.pathname}">log in again</a>
    {/if}
</p>
