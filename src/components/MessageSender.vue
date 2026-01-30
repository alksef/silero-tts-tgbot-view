<template>
  <div class="message-sender">
    <!-- Current voice label -->
    <div v-if="currentVoice.variantName" class="current-voice">
      <el-icon><Microphone /></el-icon>
      <span>{{ currentVoice.variantName }}</span>
    </div>

    <!-- Text input area -->
    <el-input
      v-model="inputText"
      type="textarea"
      :rows="3"
      placeholder="Введите текст для озвучивания..."
      @keydown.ctrl.enter="sendMessage"
      :disabled="sending || waiting || props.disabled"
      :autosize="{ minRows: 2, maxRows: 4 }"
    />

    <!-- Action buttons -->
    <div class="sender-actions">
      <!-- Status indicator -->
      <div v-if="status" class="status-indicator">
        <el-icon class="is-loading" v-if="sending || waiting"><Loading /></el-icon>
        <span>{{ status }}</span>
      </div>

      <!-- Retry button on error -->
      <el-button
        v-if="error"
        type="warning"
        @click="retrySend"
        :icon="RefreshRight"
      >
        Повторить
      </el-button>

      <!-- Send button -->
      <el-button
        type="primary"
        :icon="Promotion"
        @click="sendMessage"
        :loading="sending || waiting"
        :disabled="!inputText.trim() || props.disabled"
      >
        Отправить
      </el-button>
    </div>

    <!-- Voice response player -->
    <div v-if="voiceResult" class="voice-response">
      <div class="voice-header">
        <el-icon><Headset /></el-icon>
        <span>Голосовое сообщение</span>
      </div>
      <AudioPlayer
        :file-id="voiceResult.file_id"
        :duration="voiceResult.duration"
        :local-path="voiceResult.localPath"
        :speaker-name="voiceResult.speakerName"
        :variant-name="voiceResult.variantName"
        @download="handleDownloadVoice"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { ElMessage } from 'element-plus'
import {
  Microphone, Promotion, Loading, RefreshRight, Headset
} from '@element-plus/icons-vue'
import AudioPlayer from './AudioPlayer.vue'
import type { VoiceResult, VoiceRequestInfo } from '../types/chat'

interface VoiceInfo {
  speakerCode?: string
  speakerName?: string
  variantKey?: string
  variantName?: string
}

const props = defineProps<{
  currentVoice: VoiceInfo
  disabled?: boolean
}>()

const emit = defineEmits<{
  messageSent: []
}>()

const inputText = ref('')
const sending = ref(false)
const waiting = ref(false)
const status = ref('')
const error = ref<string>()
const voiceResult = ref<{ file_id: string; msg_id: number; duration?: number; localPath?: string; speakerName?: string; variantName?: string }>()
const lastSentText = ref('')

async function sendMessage() {
  if (!inputText.value.trim()) return

  const text = inputText.value.trim()
  lastSentText.value = text
  inputText.value = ''
  sending.value = true
  error.value = undefined
  voiceResult.value = undefined

  try {
    // Check if voice changed and send /speakers command if needed
    if (props.currentVoice.variantKey) {
      try {
        const config = await invoke<{ last_variant?: string }>('read_data_config_cmd')
        if (config.last_variant !== props.currentVoice.variantKey) {
          status.value = 'Смена голоса...'
          await invoke('send_speakers_cmd', { variantKey: props.currentVoice.variantKey })
          await invoke('update_last_variant', { variantKey: props.currentVoice.variantKey })
        }
      } catch (e) {
        console.error('Failed to check/update voice:', e)
      }
    }

    // Prepare voice info for metadata
    const voiceInfo: VoiceRequestInfo | undefined = (
      props.currentVoice.speakerCode && props.currentVoice.speakerName &&
      props.currentVoice.variantKey && props.currentVoice.variantName
    ) ? {
      speaker_code: props.currentVoice.speakerCode,
      speaker_name: props.currentVoice.speakerName,
      variant_code: props.currentVoice.variantKey,
      variant_name: props.currentVoice.variantName,
      text,
    } : undefined

    // Send text message
    status.value = 'Отправка...'
    await invoke('send_message', { text })

    // Wait for voice response
    status.value = 'Ожидание ответа...'
    waiting.value = true
    sending.value = false

    const voice = await invoke<VoiceResult>('wait_for_voice', { timeoutSecs: 120 })
    status.value = 'Скачивание...'
    waiting.value = false
    sending.value = true

    // Download voice to cache with metadata
    const localPath = await invoke<string>('download_voice_message', {
      fileId: voice.file_id,
      msgId: voice.msg_id,
      voiceInfo,
    })

    voiceResult.value = {
      file_id: voice.file_id,
      msg_id: voice.msg_id,
      duration: voice.duration,
      localPath,
      speakerName: props.currentVoice.speakerName,
      variantName: props.currentVoice.variantName,
    }

    ElMessage.success('Готово!')

    // Emit after audio is ready
    emit('messageSent')
  } catch (e) {
    console.error('Failed to send/wait for voice:', e)
    error.value = String(e)
    ElMessage.error('Ошибка: ' + String(e))
  } finally {
    sending.value = false
    waiting.value = false
    status.value = ''
  }
}

async function retrySend() {
  inputText.value = lastSentText.value
  error.value = undefined
  await sendMessage()
}

async function handleDownloadVoice() {
  if (voiceResult.value?.localPath) {
    ElMessage.success('Файл: ' + voiceResult.value.localPath)
  }
}

// Expose methods
defineExpose({
  focus: () => {
    // Focus on textarea
  },
})
</script>

<style scoped>
.message-sender {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.current-voice {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
  color: var(--el-color-primary);
  font-weight: 500;
}

.sender-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.status-indicator {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
  flex: 1;
}

.voice-response {
  padding: 12px;
  background: var(--el-fill-color-light);
  border-radius: 8px;
}

.voice-header {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 8px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
</style>
