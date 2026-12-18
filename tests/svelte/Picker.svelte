<script lang="ts">
  import { legacy } from "legacy/ui";
  let names: string[] = $state(["Éva", "Zoë"]);
</script>
{#if ready()}
  {#each visible(names) as name, i (key(name))}
    <input type="checkbox" checked={selected(name)} on:change={() => legacy(name)} />
    <Label {name} class:active={active(i)} title="Hello {display(name)}" />
  {:else}
    <p>{names.join(", ")}</p>
  {/each}
{:else if loading()}
  <Spinner />
{/if}
{#await fetchData() then data}
  <p>{format(data)}</p>
{:catch error}
  <p>{error.message}</p>
{/await}
<style lang="scss">.label { padding: 8px; }</style>
