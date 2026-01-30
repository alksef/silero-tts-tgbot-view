<template>
  <div class="server-control">
    <!-- Server toggle button -->
    <el-button
      :type="serverStatus.running ? 'danger' : 'success'"
      :icon="serverStatus.running ? SwitchButton : Promotion"
      @click="toggleServer"
      :loading="serverLoading"
      size="small"
    >
      {{ serverStatus.running ? 'Остановить' : 'Запустить' }}
    </el-button>

    <!-- Server status indicator -->
    <div class="server-status" :class="{ running: serverStatus.running }">
      <span class="status-dot"></span>
      <span class="status-text">
        {{ serverStatus.running ? `Сервер: ${serverStatus.port}` : 'Сервер: выкл' }}
      </span>
      <span v-if="serverStatus.running && serverStatus.queue_size > 0" class="queue-info">
        (очередь: {{ serverStatus.queue_size }})
      </span>
    </div>

    <!-- Port input -->
    <el-input-number
      v-model="serverPort"
      :min="1024"
      :max="65535"
      :step="1"
      size="small"
      :disabled="serverStatus.running"
      class="port-input"
      controls-position="right"
    />

    <!-- Token display with copy and regenerate buttons -->
    <div class="token-group">
      <span class="token-label">API token</span>
      <el-switch
        v-model="tokenEnabled"
        size="small"
        @change="toggleTokenEnabled"
      />
      <div class="token-input-wrapper">
        <el-input
          v-model="apiToken"
          size="small"
          readonly
          class="token-input"
        />
        <el-button
          :icon="CopyDocument"
          @click="copyToken"
          size="small"
        />
        <el-button
          :icon="RefreshRight"
          @click="regenerateToken"
          :loading="regenerateLoading"
          size="small"
        />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { ElMessage, ElMessageBox } from 'element-plus'
import { SwitchButton, Promotion, CopyDocument, RefreshRight } from '@element-plus/icons-vue'

interface ServerStatus {
  running: boolean
  port: number
  queue_size: number
}

const serverStatus = ref<ServerStatus>({ running: false, port: 0, queue_size: 0 })
const serverPort = ref(8080)
const apiToken = ref('')
const tokenEnabled = ref(true)
const serverLoading = ref(false)
const regenerateLoading = ref(false)

const emit = defineEmits<{
  'server-status-changed': [running: boolean]
}>()

let unlisten: (() => void) | null = null

// Load initial config
onMounted(async () => {
  // Get initial status
  await updateServerStatus()
  await loadConfig()

  // Listen for server status changes (instead of polling)
  unlisten = await listen<ServerStatus>('server-status', (event) => {
    const wasRunning = serverStatus.value.running
    serverStatus.value = event.payload
    // Update port from status when running
    if (event.payload.running && event.payload.port > 0) {
      serverPort.value = event.payload.port
    }
    // Notify parent if running state changed
    if (wasRunning !== event.payload.running) {
      emit('server-status-changed', event.payload.running)
    }
  })
})

onUnmounted(() => {
  if (unlisten) {
    unlisten()
  }
})

async function loadConfig() {
  try {
    const config = await invoke('read_data_config_cmd') as any
    serverPort.value = config.server_port || 8080
    apiToken.value = config.api_token || ''
    tokenEnabled.value = config.token_enabled !== false

    // Auto-start server if it was running before
    if (config.autostart_server && !serverStatus.value.running) {
      await startServer()
    }
  } catch (e) {
    console.error('Failed to load config:', e)
  }
}

async function updateServerStatus() {
  try {
    const status = await invoke('get_server_status_cmd') as ServerStatus
    const wasRunning = serverStatus.value.running
    serverStatus.value = status
    // Update port from status when running
    if (status.running && status.port > 0) {
      serverPort.value = status.port
    }
    // Notify parent if running state changed
    if (wasRunning !== status.running) {
      emit('server-status-changed', status.running)
    }
  } catch (e) {
    console.error('Failed to get server status:', e)
  }
}

async function toggleServer() {
  if (serverStatus.value.running) {
    await stopServer()
  } else {
    await startServer()
  }
}

async function startServer() {
  serverLoading.value = true
  try {
    // Save port to config first
    await invoke('save_server_port', { port: serverPort.value })
    await invoke('start_server')
    // Status will be updated via event
    ElMessage.success('Сервер запущен')
  } catch (e: any) {
    ElMessage.error(`Ошибка запуска сервера: ${e}`)
  } finally {
    serverLoading.value = false
  }
}

async function stopServer() {
  serverLoading.value = true
  try {
    await invoke('stop_server')
    // Status will be updated via event
    ElMessage.info('Сервер остановлен')
  } catch (e: any) {
    ElMessage.error(`Ошибка остановки сервера: ${e}`)
  } finally {
    serverLoading.value = false
  }
}

async function copyToken() {
  try {
    await navigator.clipboard.writeText(apiToken.value)
    ElMessage.success('Токен скопирован в буфер обмена')
  } catch (e) {
    ElMessage.error('Не удалось скопировать токен')
  }
}

async function regenerateToken() {
  try {
    await ElMessageBox.confirm(
      'При регенерации токена старый токен станет недействительным. Все текущие API клиенты получат ошибку авторизации.',
      'Подтверждение регенерации токена',
      {
        confirmButtonText: 'Регенерировать',
        cancelButtonText: 'Отмена',
        type: 'warning',
      }
    )
  } catch {
    // Пользователь отменил
    return
  }

  regenerateLoading.value = true
  try {
    const newToken = await invoke('regenerate_token_cmd') as string
    apiToken.value = newToken

    if (serverStatus.value.running) {
      ElMessage.success('Токен регенерирован. Перезапустите сервер для применения нового токена.')
    } else {
      ElMessage.success('Токен регенерирован.')
    }
  } catch (e: any) {
    ElMessage.error(`Ошибка регенерации токена: ${e}`)
  } finally {
    regenerateLoading.value = false
  }
}

async function toggleTokenEnabled(value: boolean) {
  try {
    await invoke('save_token_enabled', { enabled: value })
    ElMessage.info(value ? 'Токен включен' : 'Токен отключен - доступны любые запросы')
  } catch (e: any) {
    ElMessage.error(`Ошибка: ${e}`)
    tokenEnabled.value = !value
  }
}
</script>

<style scoped>
.server-control {
  padding: 12px 16px;
  background: var(--el-fill-color-light);
  border-bottom: 1px solid var(--el-border-color);
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.server-status {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px 10px;
  background: #e4e7ed;
  border-radius: 4px;
  font-size: 13px;
  transition: all 0.3s;
}

.server-status.running {
  background: #e1f3d8;
  color: #67c23a;
}

.status-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: #909399;
}

.server-status.running .status-dot {
  background: #67c23a;
}

.status-text {
  font-weight: 500;
}

.queue-info {
  font-size: 11px;
  opacity: 0.8;
  margin-left: 4px;
}

.port-input {
  width: 120px;
}

.token-group {
  display: flex;
  align-items: center;
  gap: 12px;
}

.token-label {
  font-size: 12px;
  color: var(--el-text-color-secondary);
  white-space: nowrap;
}

.token-input-wrapper {
  display: flex;
  align-items: center;
  gap: 0;
}

.token-input-wrapper .el-button {
  border-radius: 0;
  margin-left: -1px;
}

.token-input-wrapper .el-button:last-child {
  border-top-right-radius: 4px;
  border-bottom-right-radius: 4px;
}

.token-input {
  width: 300px;
  font-family: 'Courier New', monospace;
  font-size: 12px;
  border-top-right-radius: 0;
  border-bottom-right-radius: 0;
}
</style>
