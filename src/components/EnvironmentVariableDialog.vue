<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { Terminal, X } from "@lucide/vue";
import { useI18n } from "vue-i18n";
import { removeApiKeyEnvironmentVariable } from "../api/app";
import { translateAppError } from "../i18n/errors";
import { useDashboardStore } from "../stores/dashboard";
import type { ApiKeySummary, EnvironmentVariableScope } from "../types/domain";
import AppButton from "./ui/AppButton.vue";

const props = defineProps<{
  target: ApiKeySummary | null;
  variableName: string | null;
  scope: EnvironmentVariableScope | null;
  mode: "write" | "overwrite" | "remove";
}>();
const emit = defineEmits<{ close: []; saved: [name: string]; removed: [name: string] }>();
const { t } = useI18n();
const store = useDashboardStore();
const dialog = ref<HTMLDialogElement | null>(null);
const name = ref("");
const removing = computed(() => props.mode === "remove");
const overwriteName = ref<string | null>(null);
const pending = ref(false);
const error = ref("");

watch(() => props.target, async (target) => {
  if (target) {
    name.value = props.variableName ?? "";
    overwriteName.value = props.mode === "overwrite" ? props.variableName : null;
    error.value = "";
    await nextTick();
    if (props.target === target && !dialog.value?.open) dialog.value?.showModal();
  } else {
    dialog.value?.close();
  }
}, { flush: "post" });

function close() {
  if (!pending.value) emit("close");
}

async function submit() {
  const target = props.target;
  const variableName = name.value.trim();
  if (!target || !variableName || pending.value) return;
  pending.value = true;
  error.value = "";
  try {
    if (removing.value) {
      await removeApiKeyEnvironmentVariable(target.providerId, target.id, variableName);
      emit("removed", variableName);
      return;
    }
    const result = await store.writeEnvironmentVariable({
      providerId: target.providerId,
      keyId: target.id,
      variableName: props.variableName ? undefined : variableName,
      confirmedOverwriteName: overwriteName.value ?? undefined,
    });
    if (!result.overwriteRequired) {
      emit("saved", result.name);
      return;
    }
    overwriteName.value = result.name;
  } catch (cause) {
    error.value = translateAppError(cause, removing.value ? "errors.environmentRemoveFailed" : "errors.environmentWriteFailed");
  } finally {
    pending.value = false;
    await nextTick();
    const selector = removing.value || overwriteName.value
      ? "[data-cancel]"
      : props.variableName ? "[data-submit]" : "[data-variable-name]";
    if (dialog.value?.open) dialog.value.querySelector<HTMLElement>(selector)?.focus();
  }
}
</script>

<template>
  <Teleport to="body">
    <dialog
      ref="dialog"
      class="environment-dialog"
      aria-labelledby="environment-dialog-title"
      aria-describedby="environment-dialog-description"
      @cancel.prevent="close"
    >
      <form :aria-busy="pending" @submit.prevent="submit">
        <header>
          <span class="dialog-icon"><Terminal :size="19" aria-hidden="true" /></span>
          <div>
            <h2 id="environment-dialog-title">{{ t(removing ? "environmentVariable.removeTitle" : "environmentVariable.title") }}</h2>
            <p v-if="target">{{ target.remark || t("keyDialog.unnamed") }} · <code>{{ target.maskedValue }}</code></p>
          </div>
          <AppButton variant="ghost" size="icon-sm" :aria-label="t('common.close')" :disabled="pending" @click="close">
            <X :size="16" aria-hidden="true" />
          </AppButton>
        </header>
        <p v-if="removing" id="environment-dialog-description" class="variable-name">
          {{ t("environmentVariable.confirmRemove", { name: variableName }) }}
        </p>
        <p v-else id="environment-dialog-description">
          {{ t(scope === "systemdUser" ? "environmentVariable.systemdDescription" : "environmentVariable.description") }}
        </p>
        <label v-if="!removing && !variableName && !overwriteName">
          {{ t("environmentVariable.name") }}
          <input
            v-model="name"
            data-variable-name
            autofocus
            maxlength="128"
            autocomplete="off"
            spellcheck="false"
            :placeholder="t('environmentVariable.namePlaceholder')"
            :disabled="pending"
          />
        </label>
        <p v-else-if="!removing && !overwriteName" class="variable-name">
          {{ t("environmentVariable.name") }} <code>{{ variableName }}</code>
        </p>
        <p v-if="overwriteName" class="overwrite-message" role="alert">
          {{ t("environmentVariable.confirmOverwrite", { name: overwriteName }) }}
        </p>
        <p v-if="error" class="form-error" role="alert">{{ error }}</p>
        <footer>
          <AppButton variant="secondary" data-cancel :autofocus="Boolean(variableName)" :disabled="pending" @click="close">
            {{ t("common.cancel") }}
          </AppButton>
          <AppButton type="submit" data-submit :variant="removing || overwriteName ? 'danger' : 'primary'" :loading="pending" :disabled="!name.trim()">
            {{ t(removing ? "environmentVariable.remove" : overwriteName ? "environmentVariable.overwrite" : "environmentVariable.write") }}
          </AppButton>
        </footer>
      </form>
    </dialog>
  </Teleport>
</template>

<style scoped>
.environment-dialog {
  width: 460px;
  max-width: calc(100vw - 32px);
  padding: 24px;
  border: 1px solid var(--border);
  border-radius: 18px;
  background: var(--surface-raised);
  color: var(--text-primary);
  box-shadow: 0 28px 70px -18px rgba(15, 23, 42, .3);
}
.environment-dialog[open] { animation: environment-dialog-enter .18s ease-out; }
.environment-dialog::backdrop { background: rgba(15, 23, 42, .35); backdrop-filter: blur(8px); }
@keyframes environment-dialog-enter {
  from { opacity: 0; transform: translateY(8px) scale(.98); }
  to { opacity: 1; transform: none; }
}
@media (prefers-reduced-motion: reduce) {
  .environment-dialog[open] { animation: none; }
}
form { display: grid; gap: 14px; }
header, footer { display: flex; align-items: center; gap: 10px; }
header > div { flex: 1; min-width: 0; overflow-wrap: anywhere; }
header > .app-btn { flex-shrink: 0; }
.dialog-icon {
  display: grid;
  flex: 0 0 38px;
  height: 38px;
  place-items: center;
  border-radius: 10px;
  background: var(--interactive-hover);
  color: var(--text-secondary);
}
h2, p { margin: 0; }
h2 { font-size: 17px; }
p, label { color: var(--text-secondary); font-size: 13px; line-height: 1.55; }
header p { color: var(--text-muted); }
label { display: grid; gap: 6px; }
input {
  width: 100%;
  min-height: 40px;
  padding: 0 12px;
  border: 1px solid var(--border-strong);
  border-radius: 10px;
  background: var(--surface-raised);
  color: var(--text-primary);
  font: inherit;
}
.variable-name, .overwrite-message { overflow-wrap: anywhere; }
.overwrite-message, .form-error { color: var(--danger-text); }
footer { justify-content: flex-end; flex-wrap: wrap; margin-top: 4px; }
</style>
