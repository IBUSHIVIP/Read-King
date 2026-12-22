<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";

const props = withDefaults(
  defineProps<{
    open: boolean;
    title?: string;
    message?: string;
    confirmText?: string;
    cancelText?: string;
    danger?: boolean;
    busy?: boolean;
  }>(),
  {
    title: "请确认",
    message: "",
    confirmText: "确定",
    cancelText: "取消",
    danger: false,
    busy: false,
  }
);

const emit = defineEmits<{
  (e: "confirm"): void;
  (e: "cancel"): void;
}>();

function cancel() {
  if (props.busy) return;
  emit("cancel");
}

function onKeydown(e: KeyboardEvent) {
  if (!props.open) return;
  if (e.key === "Escape") {
    e.preventDefault();
    cancel();
  }
}

onMounted(() => window.addEventListener("keydown", onKeydown));
onBeforeUnmount(() => window.removeEventListener("keydown", onKeydown));
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="modal-mask" @click.self="cancel">
      <div class="modal confirm-dialog" role="dialog" aria-modal="true">
        <h3>{{ title }}</h3>
        <p v-if="message">{{ message }}</p>
        <slot />
        <div class="modal-foot">
          <button class="btn" :disabled="busy" @click="cancel">{{ cancelText }}</button>
          <button
            class="btn"
            :class="danger ? 'btn-danger' : 'btn-primary'"
            :disabled="busy"
            @click="emit('confirm')"
          >
            {{ busy ? "处理中…" : confirmText }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.confirm-dialog {
  width: 400px;
}
</style>