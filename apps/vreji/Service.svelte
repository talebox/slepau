<script>
    import Stats from "./Stats.svelte";

    /** Service prefix, e.g. "auth" */
    export let service;
    /** Extra stats filters (the details page passes ip/user/id) */
    export let query = {};
</script>

<h1 class="service-title">{service}</h1>
<Stats query={{ ...query, key: `${service}%` }} />
