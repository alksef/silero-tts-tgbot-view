<template>
  <div class="voice-app">
    <!-- Header -->
    <div class="app-header">
      <div class="header-left">
        <span class="header-title">TG</span>
        <span class="header-status">{{ connected ? 'Подключено' : 'Подключение...' }}</span>
        <el-button
          :icon="SwitchButton"
          circle
          size="small"
          @click="$emit('disconnect')"
        />
      </div>
    </div>

    <!-- Server Control Panel -->
    <ServerControl @server-status-changed="handleServerStatusChanged" />

    <div class="app-content">
      <!-- Left sidebar: Voice presets -->
      <div class="sidebar-left">
        <VoicePresets
          ref="voicePresetsRef"
          @voice-changed="handleVoiceChanged"
        />
      </div>

      <!-- Main content: Message sender -->
      <div class="main-content">
        <MessageSender
          ref="messageSenderRef"
          :current-voice="selectedVoice"
          :disabled="serverRunning"
          @message-sent="handleMessageSent"
        />

        <!-- Recent messages -->
        <div class="recent-messages" v-if="messages.length > 0">
          <div class="section-header">Кешированные аудио</div>
          <div class="messages-list">
            <MessageBubble
              v-for="msg in messages"
              :key="msg.id"
              :message="msg"
              @download="handleDownload"
            />
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { SwitchButton } from '@element-plus/icons-vue'
import { invoke } from '@tauri-apps/api/core'
import VoicePresets from './VoicePresets.vue'
import MessageSender from './MessageSender.vue'
import MessageBubble from './MessageBubble.vue'
import ServerControl from './ServerControl.vue'
import type { ChatMessage, CachedAudioEntry } from '../types/chat'

const props = defineProps<{
  connected: boolean
}>()

const emit = defineEmits<{
  disconnect: []
}>()

const voicePresetsRef = ref<InstanceType<typeof VoicePresets>>()
const messageSenderRef = ref<InstanceType<typeof MessageSender>>()
const selectedVoice = ref<{
  speakerCode?: string
  speakerName?: string
  variantKey?: string
  variantName?: string
}>({})
const messages = ref<ChatMessage[]>([])
const serverRunning = ref(false)

function handleServerStatusChanged(running: boolean) {
  serverRunning.value = running
}

// Load cached audios function
async function loadCachedAudios() {
  console.log('[APP] Loading cached audios...')
  try {
    const cached = await invoke<CachedAudioEntry[]>('get_cached_audios')
    console.log('[APP] Loaded cached audios:', cached.length)

    messages.value = []
    cached.forEach(entry => {
      const msg: ChatMessage = {
        id: entry.metadata.msg_id,
        text: entry.metadata.text,
        from_bot: true,
        timestamp: entry.metadata.cached_at,
        media: {
          media_type: 'voice',
          file_id: entry.metadata.file_id,
          duration: entry.metadata.duration,
          local_path: entry.local_path,
          speaker_name: entry.metadata.speaker_name,
          variant_name: entry.metadata.variant_name,
        }
      }
      messages.value.push(msg)
    })
    console.log('[APP] Total messages:', messages.value.length)
  } catch (e) {
    console.error('[APP] Failed to load cached audios:', e)
  }
}

// Load cached audios on mount
onMounted(async () => {
  await loadCachedAudios()
})

function handleVoiceChanged(data: {
  speakerCode: string
  speakerName: string
  variantKey: string
  variantName: string
}) {
  selectedVoice.value = data
  console.log('[VOICE] Changed to:', data)
}

function handleMessageSent() {
  console.log('[APP] Message sent, reloading cache...')
  loadCachedAudios()
}

async function handleDownload(fileId: string) {
  // Handle download from message bubble
  console.log('[APP] Download:', fileId)
}
</script>

<style scoped>
.voice-app {
  display: flex;
  flex-direction: column;
  height: 100vh;
}

.app-header {
  padding: 12px 16px;
  background: var(--el-fill-color-light);
  border-bottom: 1px solid var(--el-border-color);
}

.header-left {
  display: flex;
  align-items: center;
  gap: 12px;
}

.header-title {
  font-size: 16px;
  font-weight: 600;
}

.header-status {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.app-content {
  display: flex;
  flex: 1;
  overflow: hidden;
}

.sidebar-left {
  width: 280px;
  padding: 16px;
  border-right: 1px solid var(--el-border-color);
  overflow-y: auto;
}

.main-content {
  flex: 1;
  display: flex;
  flex-direction: column;
  padding: 16px;
  overflow-y: auto;
}

.recent-messages {
  margin-top: 16px;
  flex: 1;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  width: 100%;
}

.section-header {
  font-size: 12px;
  font-weight: 600;
  color: var(--el-text-color-secondary);
  padding: 8px 0;
  text-transform: uppercase;
  letter-spacing: 0.5px;
}

.messages-list {
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 100%;
}

.messages-list :deep(.message-bubble) {
  max-width: 100%;
}
</style>
