<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Check, ImagePlus, Plus, Trash2, X } from "@lucide/vue";
import { useI18n } from "vue-i18n";
import AppButton from "./ui/AppButton.vue";
import EnvironmentVariableNameField from "./ui/EnvironmentVariableNameField.vue";
import ProviderValidationFields from "./ProviderValidationFields.vue";
import { builtinProviderCatalog, getBuiltinProviderName } from "../data/providerCatalog";
import { effectiveLocale } from "../i18n";
import type { CustomProviderInput, ProviderSummary, ProviderValidation } from "../types/domain";
import { createEmptyValidation, normalizeProviderValidation, validateProviderValidation } from "../utils/providerValidation";

const props = defineProps<{
  open: boolean;
  configuredProviders: Pick<ProviderSummary, "id" | "name">[];
}>();
const { t } = useI18n();

const emit = defineEmits<{
  close: [];
  addBuiltin: [providerId: string, environmentVariableName?: string];
  addCustom: [input: CustomProviderInput];
}>();

const mode = ref<"builtin" | "custom">("builtin");
const selectedProviderId = ref("");
const builtinEnvironmentVariableName = ref("");
const customName = ref("");
const customPlatformUrl = ref("");
const customEnvironmentVariableName = ref("");
const customLogo = ref("");
const customValidation = ref<ProviderValidation>(createEmptyValidation());
const avatarInput = ref<HTMLInputElement | null>(null);
const error = ref("");

const availableProviders = computed(() => builtinProviderCatalog.map((provider) => {
  const configuredProvider = props.configuredProviders.find((item) => item.id === provider.id);
  return {
    ...provider,
    name: configuredProvider?.name ?? getBuiltinProviderName(provider, effectiveLocale.value),
    configured: Boolean(configuredProvider),
  };
}));

watch(() => props.open, (isOpen) => {
  if (!isOpen) return;
  error.value = "";
  selectedProviderId.value = "";
  builtinEnvironmentVariableName.value = "";
  customName.value = "";
  customPlatformUrl.value = "";
  customEnvironmentVariableName.value = "";
  customLogo.value = "";
  customValidation.value = createEmptyValidation();
  if (avatarInput.value) avatarInput.value.value = "";
  mode.value = "builtin";
});

function submitBuiltin() {
  if (!selectedProviderId.value) {
    error.value = t("providerDialog.errors.selectBuiltin");
    return;
  }
  emit("addBuiltin", selectedProviderId.value, builtinEnvironmentVariableName.value.trim() || undefined);
}

function submitCustom() {
  const name = customName.value.trim();
  if (!name) {
    error.value = t("providerDialog.errors.nameRequired");
    return;
  }
  const validationError = validateProviderValidation(customValidation.value);
  if (validationError) {
    error.value = t(`providerDialog.errors.${validationError}`);
    return;
  }
  emit("addCustom", {
    name,
    platformUrl: ensureHttpsPrefix(),
    logo: customLogo.value || undefined,
    validation: normalizeProviderValidation(customValidation.value),
    environmentVariableName: customEnvironmentVariableName.value.trim() || undefined,
  });
}

function ensureHttpsPrefix() {
  const value = customPlatformUrl.value.trim();
  if (value && !/^https?:\/\//i.test(value)) {
    customPlatformUrl.value = `https://${value}`;
  }
  return customPlatformUrl.value.trim();
}

function selectAvatar() {
  avatarInput.value?.click();
}

function handleAvatarChange(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;

  if (!["image/png", "image/jpeg", "image/webp"].includes(file.type)) {
    error.value = t("providerDialog.errors.invalidAvatarType");
    input.value = "";
    return;
  }
  if (file.size > 2 * 1024 * 1024) {
    error.value = t("providerDialog.errors.avatarTooLarge");
    input.value = "";
    return;
  }

  const reader = new FileReader();
  reader.onload = () => {
    customLogo.value = typeof reader.result === "string" ? reader.result : "";
    error.value = "";
  };
  reader.onerror = () => {
    error.value = t("providerDialog.errors.avatarReadFailed");
  };
  reader.readAsDataURL(file);
}

function removeAvatar() {
  customLogo.value = "";
  if (avatarInput.value) avatarInput.value.value = "";
}
</script>

<template>
  <Teleport to="body">
    <Transition name="dialog-fade">
      <div v-if="open" class="dialog-backdrop" role="presentation" @click.self="emit('close')">
        <section class="provider-config-dialog" role="dialog" aria-modal="true" aria-labelledby="provider-config-title">
          <header class="dialog-header">
            <div>
              <h2 id="provider-config-title">{{ t("providerDialog.configurationTitle") }}</h2>
              <p class="dialog-subtitle">{{ t("providerDialog.configurationDescription") }}</p>
            </div>
            <AppButton variant="ghost" size="icon-sm" :aria-label="t('common.close')" @click="emit('close')">
              <X :size="15" :stroke-width="2" />
            </AppButton>
          </header>

          <!-- 现代分段选择器（轻快滑动） -->
          <div class="dialog-segmented-tabs" role="tablist" :aria-label="t('providerDialog.configurationType')">
            <div
              class="tab-indicator"
              :style="{
                transform: mode === 'builtin' ? 'translateX(0%)' : 'translateX(100%)'
              }"
            />
            <button
              :class="{ active: mode === 'builtin' }"
              type="button"
              role="tab"
              :aria-selected="mode === 'builtin'"
              @click="mode = 'builtin'; error = ''"
            >
              {{ t("providerDialog.builtinTab") }}
            </button>
            <button
              :class="{ active: mode === 'custom' }"
              type="button"
              role="tab"
              :aria-selected="mode === 'custom'"
              @click="mode = 'custom'; error = ''"
            >
              {{ t("providerDialog.customTab") }}
            </button>
          </div>

          <!-- 窗口内容区：绝对尺寸锁定，零晃动零跳跃 -->
          <div class="dialog-body">
            <Transition name="tab-crossfade" mode="out-in">
              <div v-if="mode === 'builtin'" key="builtin" class="tab-pane builtin-provider-pane">
                <div class="provider-scroll-wrap">
                  <div class="provider-option-grid">
                    <button
                      v-for="provider in availableProviders"
                      :key="provider.id"
                      class="provider-option"
                      :class="{ selected: selectedProviderId === provider.id, configured: provider.configured }"
                      :disabled="provider.configured"
                      type="button"
                      @click="selectedProviderId = provider.id; builtinEnvironmentVariableName = ''; error = ''"
                    >
                      <img :src="provider.logo" :alt="t('common.providerIconAlt', { name: provider.name })" />
                      <span class="provider-title">{{ provider.name }}</span>
                      <Check v-if="provider.configured" :size="13" :stroke-width="2.5" class="configured-check" :aria-label="t('providerDialog.configured')" />
                    </button>
                  </div>
                </div>
                <EnvironmentVariableNameField v-if="selectedProviderId" v-model="builtinEnvironmentVariableName" use-preset-when-empty />
              </div>

              <div v-else key="custom" class="tab-pane custom-provider-form">
                <div class="custom-avatar-field">
                  <div class="form-label-row">
                    <span>{{ t("providerDialog.avatar") }}</span>
                    <span class="form-optional">{{ t("common.optional") }}</span>
                  </div>
                  <div class="custom-avatar-picker">
                    <img v-if="customLogo" :src="customLogo" :alt="t('common.selectedProviderAvatarAlt')" />
                    <ImagePlus v-else :size="20" :stroke-width="1.8" aria-hidden="true" />
                    <input ref="avatarInput" class="custom-avatar-file" type="file" accept="image/png,image/jpeg,image/webp" @change="handleAvatarChange" />
                    <AppButton variant="secondary" size="sm" type="button" @click="selectAvatar">
                      <ImagePlus :size="13" :stroke-width="2" />
                      <span>{{ t(customLogo ? "common.replaceImage" : "common.uploadImage") }}</span>
                    </AppButton>
                    <AppButton v-if="customLogo" variant="ghost" size="icon-sm" type="button" :aria-label="t('common.removeAvatar')" @click="removeAvatar">
                      <Trash2 :size="14" :stroke-width="2" />
                    </AppButton>
                    <small>{{ t("providerDialog.avatarHelp") }}</small>
                  </div>
                </div>
                <div class="form-group">
                  <div class="form-label-row">
                    <label for="custom-name">{{ t("providerDialog.name") }}</label>
                    <span class="form-required">{{ t("common.required") }}</span>
                  </div>
                  <input
                    id="custom-name"
                    v-model="customName"
                    maxlength="64"
                    :placeholder="t('providerDialog.namePlaceholder')"
                    autofocus
                  />
                </div>

                <div class="form-group">
                  <div class="form-label-row">
                    <label for="custom-url">{{ t("providerDialog.platformUrl") }}</label>
                    <span class="form-optional">{{ t("common.optional") }}</span>
                  </div>
                  <input
                    id="custom-url"
                    v-model="customPlatformUrl"
                    type="text"
                    inputmode="url"
                    placeholder="https://platform.example.com"
                    @blur="ensureHttpsPrefix"
                  />
                </div>
                <EnvironmentVariableNameField v-model="customEnvironmentVariableName" />
                <ProviderValidationFields v-model="customValidation" />
              </div>
            </Transition>
          </div>

          <!-- 预留错误提示位，防止出现报错时撑开对话框 -->
          <div class="dialog-error-slot">
            <p v-if="error" class="dialog-error" role="alert">{{ error }}</p>
          </div>

          <footer class="dialog-footer">
            <AppButton variant="secondary" @click="emit('close')">{{ t("common.cancel") }}</AppButton>
            <AppButton variant="primary" @click="mode === 'builtin' ? submitBuiltin() : submitCustom()">
              <Plus :size="15" :stroke-width="2.2" />
              <span>{{ t("providerDialog.addConfiguration") }}</span>
            </AppButton>
          </footer>
        </section>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
/* 弹窗整体淡入淡出动画 */
.dialog-fade-enter-active,
.dialog-fade-leave-active {
  transition: opacity 0.15s ease-out;
}

.dialog-fade-enter-from,
.dialog-fade-leave-to {
  opacity: 0;
}

.dialog-fade-enter-active .provider-config-dialog,
.dialog-fade-leave-active .provider-config-dialog {
  transition: transform 0.16s cubic-bezier(0.16, 1, 0.3, 1);
}

.dialog-fade-enter-from .provider-config-dialog,
.dialog-fade-leave-to .provider-config-dialog {
  transform: translateY(8px) scale(0.985);
}

/* 弹窗主体尺寸锁定：宽高严格固定，彻底消除任何抖动与尺寸微变 */
.provider-config-dialog {
  width: 580px;
  max-width: calc(100vw - 32px);
  padding: 24px 26px;
  border-radius: 16px;
  background: var(--surface-raised);
  box-shadow: 0 25px 60px -15px rgba(15, 23, 42, 0.25);
  box-sizing: border-box;
}

.dialog-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.dialog-header h2 {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.dialog-subtitle {
  margin: 4px 0 0;
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.4;
}

/* 分段指示器轻快滑动切换 */
.dialog-segmented-tabs {
  position: relative;
  display: grid;
  grid-template-columns: 1fr 1fr;
  margin-top: 18px;
  padding: 3px;
  background: var(--surface-muted);
  border-radius: 9px;
  user-select: none;
  box-sizing: border-box;
}

.tab-indicator {
  position: absolute;
  top: 3px;
  left: 3px;
  width: calc(50% - 3px);
  height: calc(100% - 6px);
  background: var(--surface-raised);
  border-radius: 7px;
  box-shadow: 0 1px 3px rgba(15, 23, 42, 0.08), 0 1px 2px rgba(15, 23, 42, 0.04);
  transition: transform 0.18s cubic-bezier(0.16, 1, 0.3, 1);
  pointer-events: none;
  z-index: 1;
}

.dialog-segmented-tabs button {
  position: relative;
  z-index: 2;
  height: 32px;
  color: var(--text-muted);
  font-size: 13px;
  font-weight: 500;
  border-radius: 7px;
  cursor: pointer;
  border: none;
  background: transparent;
  transition: color 0.15s ease, font-weight 0.15s ease;
}

.dialog-segmented-tabs button.active {
  color: var(--text-primary);
  font-weight: 600;
}

/* 核心内容区容器：严格锁定宽高，防止过渡期间产生高度塌陷抖动 */
.dialog-body {
  width: 100%;
  height: 280px;
  min-height: 280px;
  max-height: 280px;
  margin: 16px 0 10px;
  position: relative;
  overflow: hidden;
  box-sizing: border-box;
}

.tab-pane {
  width: 100%;
  height: 100%;
  box-sizing: border-box;
}

/* 快速丝滑的内容切换过渡 */
.tab-crossfade-enter-active,
.tab-crossfade-leave-active {
  transition: opacity 0.14s ease-out,
              transform 0.14s cubic-bezier(0.16, 1, 0.3, 1);
  width: 100%;
  height: 100%;
}

.tab-crossfade-enter-from {
  opacity: 0;
  transform: translateY(4px);
}

.tab-crossfade-leave-to {
  opacity: 0;
  transform: translateY(-4px);
}

/* 内置供应商滚动容器与极简精致滑条 */
.provider-scroll-wrap {
  height: 100%;
  overflow-y: scroll;
  padding-right: 4px;
  scrollbar-width: thin;
  scrollbar-color: var(--scrollbar) transparent;
}

.builtin-provider-pane { display: flex; flex-direction: column; gap: 10px; padding-inline: 4px; }
.builtin-provider-pane .provider-scroll-wrap { flex: 1; min-height: 0; }

.provider-scroll-wrap::-webkit-scrollbar {
  width: 5px;
}

.provider-scroll-wrap::-webkit-scrollbar-track {
  background: transparent;
}

.provider-scroll-wrap::-webkit-scrollbar-thumb {
  background: var(--scrollbar);
  border-radius: 999px;
  transition: background 0.15s ease;
}

.provider-scroll-wrap::-webkit-scrollbar-thumb:hover {
  background: var(--scrollbar-hover);
}

/* 内置供应商网格排版 */
.provider-option-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  width: 100%;
  padding-bottom: 2px;
}

.provider-option {
  position: relative;
  display: flex;
  align-items: center;
  gap: 9px;
  height: 48px;
  padding: 0 12px;
  color: var(--text-secondary);
  font-size: 13px;
  text-align: left;
  border-radius: 9px;
  background: var(--surface-app);
  cursor: pointer;
  transition: background 0.14s ease, transform 0.12s ease, box-shadow 0.14s ease;
}

.provider-option img {
  width: 22px;
  height: 22px;
  object-fit: contain;
  flex-shrink: 0;
}

.provider-title {
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.provider-option:hover:not(:disabled) {
  color: var(--text-primary);
  background: var(--surface-muted);
  transform: translateY(-1px);
}

.provider-option.selected {
  color: var(--text-primary);
  background: var(--surface-muted);
  box-shadow: inset 0 0 0 2px var(--text-primary);
}

.provider-option.configured {
  color: var(--text-subtle);
  cursor: default;
  background: var(--surface-app);
  opacity: 0.65;
}

.configured-check {
  position: absolute;
  top: 6px;
  right: 6px;
  color: var(--success-text);
}

/* 自定义供应商表单排版：完美上下垂直居中 */
.custom-provider-form {
  display: flex;
  flex-direction: column;
  justify-content: flex-start;
  gap: 14px;
  height: 100%;
  padding: 0 4px;
  overflow-y: auto;
}

:global(:root[data-theme="dark"] .provider-option img) {
  padding: 2px;
  border-radius: 5px;
  background: rgba(255, 255, 255, 0.92);
  box-sizing: border-box;
}

.custom-avatar-field {
  display: grid;
  gap: 7px;
}

.custom-avatar-field > .form-label-row > span:first-child {
  color: var(--text-strong);
  font-size: 13px;
  font-weight: 600;
}

.custom-avatar-picker {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 42px;
}

.custom-avatar-picker > img,
.custom-avatar-picker > svg {
  display: grid;
  width: 42px;
  height: 42px;
  flex: 0 0 42px;
  place-items: center;
  color: var(--text-subtle);
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface-app);
  object-fit: cover;
}

.custom-avatar-file {
  display: none;
}

.custom-avatar-picker small {
  margin-left: auto;
  color: var(--text-subtle);
  font-size: 11px;
  white-space: nowrap;
}

.form-group {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.form-label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.form-label-row label {
  color: var(--text-strong);
  font-size: 13px;
  font-weight: 600;
}

.form-required {
  color: var(--text-muted);
  font-size: 11.5px;
  font-weight: 400;
}

.form-optional {
  color: var(--text-subtle);
  font-size: 11.5px;
  font-weight: 400;
}

.custom-provider-form input,
.provider-config-dialog :deep(.environment-name-input) {
  height: 42px;
  padding: 0 13px;
  color: var(--text-primary);
  font-size: 13px;
  border: 0;
  border-radius: 9px;
  outline: 0;
  background: var(--surface-muted);
  transition: background 0.15s ease, box-shadow 0.15s ease;
}

.custom-provider-form input::placeholder,
.provider-config-dialog :deep(.environment-name-input)::placeholder {
  color: var(--text-subtle);
  font-size: 12.5px;
}

.custom-provider-form input:focus,
.provider-config-dialog :deep(.environment-name-input):focus {
  background: var(--surface-raised);
  box-shadow: 0 0 0 2px rgba(15, 23, 42, 0.2), 0 2px 8px rgba(15, 23, 42, 0.04);
}

/* 错误提示占位槽（固定高度 18px，有无报错都不会挤压导致弹窗尺寸变化） */
.dialog-error-slot {
  height: 18px;
  margin-bottom: 8px;
  display: flex;
  align-items: center;
}

.dialog-error {
  margin: 0;
  color: var(--danger-text);
  font-size: 12px;
  font-weight: 500;
}

.dialog-footer {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}
</style>
