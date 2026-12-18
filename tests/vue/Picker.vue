<!-- <script>ignored()</script> -->
<script setup lang="ts">
import { legacy } from "legacy/ui";
const names: string[] = ["Éva", "Zoë"];
</script>
<template>
  <section v-if="names.length">
    <input type="checkbox" :checked="ready" @change="legacy()" />
    <template v-for="name in names"><span>{{ name }}</span></template>
    <p>{{ names.join(", ") }}</p>
  </section>
</template>
<style scoped lang="scss">
$gap: 16px;
</style>
<style>.label { padding: 8px; }</style>
