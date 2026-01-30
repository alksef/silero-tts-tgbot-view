<template>
  <div class="chat-container">
    <!-- Header -->
    <div class="chat-header">
      <div class="header-info">
        <h3>@silero_voice_bot</h3>
        <span class="header-status">{{ connected ? 'Подключен' : 'Подключение...' }}</span>
      </div>
      <div class="header-actions">
        <el-tooltip content="Parse Speakers" placement="bottom">
          <el-button
            :icon="Download"
            circle
            size="small"
            @click="handleParseSpeakers"
            :loading="parsingSpeakers"
            type="success"
          />
        </el-tooltip>
        <el-tooltip content="Запустить цикл обновлений (консоль)" placement="bottom">
          <el-button
            :icon="VideoPlay"
            circle
            size="small"
            @click="handleStartLoop"
            :loading="loopStarting"
          />
        </el-tooltip>
        <el-tooltip content="Получить следующее обновление (консоль)" placement="bottom">
          <el-button
            :icon="Document"
            circle
            size="small"
            @click="handleReceiveUpdate"
            :loading="receiving"
          />
        </el-tooltip>
        <el-button
          :icon="SwitchButton"
          circle
          size="small"
          @click="$emit('disconnect')"
        />
      </div>
    </div>

    <!-- История сообщений -->
    <div class="messages" ref="messagesRef">
      <el-empty
        v-if="messages.length === 0 && !loading"
        description="Нет сообщений"
      />

      <MessageBubble
        v-for="msg in messages"
        :key="msg.id"
        :message="msg"
        @download="handleDownload"
      />

      <div v-if="loading" class="loading">
        <el-icon class="is-loading"><Loading /></el-icon>
      </div>
    </div>

    <!-- Панель ввода -->
    <div class="input-panel">
      <el-input
        v-model="inputText"
        type="textarea"
        :rows="2"
        placeholder="Введите сообщение..."
        @keydown.ctrl.enter="sendMessage"
        :disabled="sending"
        :autosize="{ minRows: 2, maxRows: 4 }"
      />

      <el-button
        type="primary"
        :icon="Promotion"
        @click="sendMessage"
        :loading="sending"
        circle
        :disabled="!inputText.trim()"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, nextTick, onUnmounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { ElMessage } from 'element-plus'
import { Promotion, SwitchButton, Loading, Document, VideoPlay, Download } from '@element-plus/icons-vue'
import MessageBubble from './MessageBubble.vue'
import type { ChatMessage, SpeakersParseResult } from '../types/chat'

const props = defineProps<{
  connected: boolean
}>()

const emit = defineEmits<{
  disconnect: []
}>()

const messages = ref<ChatMessage[]>([])
const inputText = ref('')
const sending = ref(false)
const loading = ref(false)
const receiving = ref(false)
const loopStarting = ref(false)
const parsingSpeakers = ref(false)
const messagesRef = ref<HTMLElement | null>(null)

let unlisten: (() => void) | null = null

async function loadHistory() {
  loading.value = true
  try {
    const history = await invoke<ChatMessage[]>('get_chat_history')
    messages.value = history
    await scrollToBottom()
  } catch (e) {
    console.error('Failed to load history:', e)
    ElMessage.error('Не удалось загрузить историю')
  } finally {
    loading.value = false
  }
}

async function sendMessage() {
  if (!inputText.value.trim()) return

  const text = inputText.value.trim()
  inputText.value = ''
  sending.value = true

  try {
    await invoke('send_message', { text })

    // Добавляем сообщение в локальный список (оптимистично)
    // Ответ бота придет через событие
    await loadHistory()
  } catch (e) {
    console.error('Failed to send message:', e)
    ElMessage.error('Не удалось отправить сообщение')
    inputText.value = text // Восстанавливаем текст
  } finally {
    sending.value = false
  }
}

async function handleDownload(fileId: string) {
  try {
    const localPath = await invoke<string>('download_media', { fileId })
    ElMessage.success('Файл скачан')

    // Обновляем сообщение с путем к файлу
    const msg = messages.value.find(m => m.media?.file_id === fileId)
    if (msg && msg.media) {
      msg.media.local_path = localPath
    }
  } catch (e) {
    console.error('Failed to download media:', e)
    ElMessage.error('Не удалось скачать файл')
  }
}

/// Получить следующее обновление от Telegram и вывести меню в консоль
/// Используется для отладки и изучения структуры меню от бота
async function handleReceiveUpdate() {
  receiving.value = true
  try {
    const result = await invoke<string>('receive_next_update')
    console.log('[DEBUG] receive_next_update result:', result)
    ElMessage.success('Обновление получено, смотрите консоль (F12)')
  } catch (e) {
    console.error('Failed to receive update:', e)
    ElMessage.error('Не удалось получить обновление: ' + String(e))
  } finally {
    receiving.value = false
  }
}

/// Запустить непрерывный цикл получения обновлений
/// Обновления будут выводиться в консоль в реальном времени
async function handleStartLoop() {
  loopStarting.value = true
  try {
    const result = await invoke<string>('start_updates_loop')
    console.log('[DEBUG] start_updates_loop result:', result)
    ElMessage.success({
      message: 'Цикл обновлений запущен! Откройте консоль (F12) для просмотра.',
      duration: 5000
    })
  } catch (e) {
    console.error('Failed to start updates loop:', e)
    ElMessage.error('Не удалось запустить цикл: ' + String(e))
  } finally {
    loopStarting.value = false
  }
}

/// Парсить все speakers из бота и сохранить в JSON файл
async function handleParseSpeakers() {
  parsingSpeakers.value = true
  try {
    const result = await invoke<SpeakersParseResult>('parse_speakers')
    console.log('[PARSE] Speakers parse result:', result)

    if (result.success) {
      ElMessage.success({
        message: `${result.message}\nФайл: ${result.file_path || 'speakers.json'}`,
        duration: 5000
      })
    } else {
      ElMessage.warning({
        message: `${result.message}\nОшибок: ${result.errors.length}`,
        duration: 5000
      })
    }

    if (result.errors.length > 0) {
      console.warn('[PARSE] Errors:', result.errors)
    }
  } catch (e) {
    console.error('Failed to parse speakers:', e)
    ElMessage.error('Не удалось распарсить speakers: ' + String(e))
  } finally {
    parsingSpeakers.value = false
  }
}

async function scrollToBottom() {
  await nextTick()
  if (messagesRef.value) {
    messagesRef.value.scrollTop = messagesRef.value.scrollHeight
  }
}

onMounted(async () => {
  await loadHistory()

  // Слушаем новые сообщения от бота (через Tauri events)
  // Для этого нужно будет добавить event emitter в Rust
  unlisten = await listen<ChatMessage>('new_message', (event) => {
    messages.value.push(event.payload)
    scrollToBottom()
  })
})

onUnmounted(() => {
  unlisten?.()
})
</script>

<style scoped>
.chat-container {
  display: flex;
  flex-direction: column;
  height: 600px;
  border-radius: 12px;
  overflow: hidden;
  border: 1px solid var(--el-border-color);
}

.chat-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 12px 16px;
  background: var(--el-fill-color-light);
  border-bottom: 1px solid var(--el-border-color);
}

.header-info {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.header-info h3 {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
}

.header-status {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.header-actions {
  display: flex;
  gap: 8px;
}

.messages {
  flex: 1;
  overflow-y: auto;
  padding: 16px;
  display: flex;
  flex-direction: column;
}

.loading {
  display: flex;
  justify-content: center;
  padding: 20px;
}

.input-panel {
  display: flex;
  gap: 8px;
  padding: 12px 16px;
  background: var(--el-fill-color-light);
  border-top: 1px solid var(--el-border-color);
}

.input-panel .el-textarea {
  flex: 1;
}
</style>
