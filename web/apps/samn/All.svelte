<script>
  import Node from "./Node.svelte";
  import { db } from "./store";

  // Get nodes here
  let nodes = [];
  let incoming = db.subscribeTo("views/nodes");

  $: {
    if ($incoming) {
      nodes = Object.values($incoming).sort((a, b) => (a.id > b.id ? 1 : -1));
    }
  }
</script>

<div style="gap: 8px" class="grid-r">
  {#each nodes as node}
    <!-- <Link to={`node/${node.id}`}> -->
    <Node {node} />
    <!-- </Link> -->
  {/each}
</div>

<!-- First boot used to be a blank page (docs/ui/plan.md §Owed, S2). Two
     different facts, two different lines: `views/nodes` is `undefined` until
     the box's first reply, and an answered-but-empty view means no node has
     checked in — which docs/family_services.md:540-542 calls the designed
     first boot: empty, with nodes appearing as they check in. -->
{#if !$incoming}
  <p class="empty">Waiting for the box to say which nodes have checked in…</p>
{:else if !nodes.length}
  <p class="empty">
    No node has checked in yet. One appears here the moment it does.
  </p>
{/if}

<style>
  .empty {
    margin: 32px 0;
    text-align: center;
    opacity: 0.6;
  }
  .grid-r {
    display: grid;
    --cols: 1;
    grid-template-columns: repeat(var(--cols), 1fr);
  }

  @media (min-width: 36rem) {
    .grid-r {
      --cols: 2;
    }
  }
</style>
