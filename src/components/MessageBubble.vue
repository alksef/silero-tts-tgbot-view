<template>
  <div :class="['message-bubble', { from_bot: message.from_bot }]">
    <p v-if="message.text" class="message-text">{{ message.text }}</p>

    <!-- Медиа вложения -->
    <div v-if="message.media" class="media-attachment">
      <!-- Голосовое сообщение -->
      <AudioPlayer
        v-if="message.media.media_type === 'voice'"
        :file-id="message.media.file_id"
        :duration="message.media.duration"
        :local-path="message.media.local_path"
        :speaker-name="message.media.speaker_name"
        :variant-name="message.media.variant_name"
        @download="$emit('download', message.media.file_id)"
      />

      <!-- Документ -->
      <el-button
        v-else-if="message.media.media_type === 'document'"
        :icon="Download"
        size="small"
        @click="$emit('download', message.media.file_id)"
      >
        {{ message.media.file_name || 'Документ' }}
      </el-button>
    </div>

    <div class="message-time">
      {{ formatTime(message.timestamp) }}
    </div>
  </div>
</template>

<script setup lang="ts">
import { Download } from '@element-plus/icons-vue'
import AudioPlayer from './AudioPlayer.vue'
import type { ChatMessage } from '../types/chat'

interface Props {
  message: ChatMessage
}

defineProps<Props>()

defineEmits<{
  playAudio: [fileId: string]
  download: [fileId: string]
}>()

function formatTime(timestamp: number): string {
  const date = new Date(timestamp * 1000)
  return date.toLocaleTimeString('ru-RU', {
    hour: '2-digit',
    minute: '2-digit'
  })
}
</script>

<style scoped>
.message-bubble {
  display: flex;
  flex-direction: column;
  max-width: 70%;
  padding: 10px 14px;
  border-radius: 18px;
  margin-bottom: 8px;
  gap: 8px;
}

.message-bubble.from_bot {
  align-self: flex-start;
  background: var(--el-bg-color);
  border-bottom-left-radius: 4px;
}

.message-bubble:not(.from_bot) {
  align-self: flex-end;
  background: var(--el-color-primary);
  color: white;
  border-bottom-right-radius: 4px;
}

.message-bubble:not(.from_bot) .message-time {
  color: rgba(255, 255, 255, 0.8);
}

.message-text {
  margin: 0;
  word-wrap: break-word;
  white-space: pre-wrap;
}

.message-time {
  font-size: 11px;
  color: var(--el-text-color-secondary);
  align-self: flex-end;
  margin-top: 4px;
}

.media-attachment {
  margin-top: 4px;
}
</style>
