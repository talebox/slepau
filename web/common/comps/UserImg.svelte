<script>
  import { fade } from "svelte/transition";
  import {user_claims } from "@stores/user";
</script>

<!--
  Sizes are ladder values (125/250/500), not the CSS pixel sizes they serve:
  bounds quantize *up*, so `max=80_2` named an artifact the service never builds
  and the srcset paths were missing the service prefix entirely.
-->
<img
    class="photo"
    in:fade
    alt="user"
    style={
      /** Make it obvious this is an admin */
    user_claims.admin ? "outline-color:#ef6c00;outline-width: 2px" : ""}
    src={user_claims?.photo ? `/media/media/${user_claims?.photo}?max=125_2` : ""}
    srcset={user_claims?.photo
      ? `/media/media/${user_claims?.photo}?max=125_2,
        /media/media/${user_claims?.photo}?max=250_2 2x,
        /media/media/${user_claims?.photo}?max=500_2 3x`
      : ""}
  />

<style>
  .photo {
    flex: 0 0 auto;
    border-radius: 999px;
    background: #1375d190;
    outline: 1px solid var(--text-main);
    /* text-align: center; */
    /* padding-block: 1em; */
    width: 80px;
    height: 80px;
    display: flex;
    justify-content: center;
    align-items: center;
    /* So that the image doesn't stretch */
    object-fit: cover;
  }
</style>
