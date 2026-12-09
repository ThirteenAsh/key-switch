<script setup lang="ts">
import { useI18n } from "vue-i18n";

defineProps<{ usePresetWhenEmpty?: boolean }>();
const name = defineModel<string>({ required: true });
const { t } = useI18n();
</script>

<template>
  <label class="environment-name-field">
    <span class="environment-name-label">
      <span>{{ t("environmentVariable.name") }}</span>
      <span class="environment-name-optional">{{ t("common.optional") }}</span>
    </span>
    <input v-model="name" class="environment-name-input" maxlength="128" autocomplete="off" spellcheck="false"
      :placeholder="t(usePresetWhenEmpty ? 'environmentVariable.usePreset' : 'environmentVariable.namePlaceholder')" />
  </label>
</template>

<style scoped>
.environment-name-field { display: grid; gap: 7px; font-size: 13px; color: var(--text-strong); font-weight: 600; }
.environment-name-label { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.environment-name-optional { color: var(--text-subtle); font-size: 11.5px; font-weight: 400; }
</style>
