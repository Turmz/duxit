<i18n>{ "en": { "a": { "b": 1 }}}</i18n>
<docs>Use x < y here.</docs>
<script setup>const data = await load()</script>
<template>
  <UiCheckbox :modelValue="checked" />
  <div :class="{ active: isOn(), done: d, ...buildClasses() }"
       :title="ok &amp;&amp; names.join(&quot;, &quot;)"
       :[getPropName()]="value" v-on:[getEvent()]="first(); second()" />
  <pre v-pre><span :class="ignored()">{{ legacy() }}</span></pre>
  <ul role="menu" @keydown="handle" />
</template>
