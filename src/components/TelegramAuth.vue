<template>
  <!-- Initial State -->
  <div v-if="state === 'idle'" class="auth-container">
    <el-card class="auth-card" shadow="hover">
      <div class="state-content">
        <el-button type="primary" @click="handleConnect" :loading="loading">
          Подключиться к Telegram
        </el-button>
        <p v-if="error" class="error-message">{{ error }}</p>
      </div>
    </el-card>
  </div>

  <!-- Code Required State -->
  <div v-else-if="state === 'code_required'" class="auth-container">
    <el-card class="auth-card" shadow="hover">
      <div class="state-content">
        <p>Введите код подтверждения из Telegram:</p>
        <el-input
          v-model="code"
          placeholder="Код из Telegram"
          @keyup.enter="handleSubmitCode"
          :maxlength="10"
          class="code-input"
        />
        <el-button
          type="primary"
          @click="handleSubmitCode"
          :loading="loading"
          class="submit-btn"
        >
          Подтвердить
        </el-button>
        <p v-if="error" class="error-message">{{ error }}</p>
      </div>
    </el-card>
  </div>

  <!-- Error State -->
  <div v-else-if="state === 'error'" class="auth-container">
    <el-card class="auth-card" shadow="hover">
      <div class="state-content">
        <p class="error-message">{{ error || 'Произошла ошибка' }}</p>
        <el-button type="primary" @click="handleConnect">
          Попробовать снова
        </el-button>
      </div>
    </el-card>
  </div>

  <!-- Connected State -->
  <VoiceApp
    v-else-if="state === 'connected'"
    :connected="true"
    @disconnect="handleDisconnect"
  />
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { ElMessage } from 'element-plus'
import VoiceApp from './VoiceApp.vue'

type AuthState = 'idle' | 'code_required' | 'connected'

const state = ref<AuthState>('idle')
const loading = ref(false)
const code = ref('')
const username = ref('')
const error = ref('')

async function handleConnect() {
  loading.value = true
  error.value = ''

  try {
    // Инициализируем клиент
    await invoke('init_client')

    // Проверяем авторизацию
    const isAuthorized = await invoke<boolean>('check_authorization')

    if (isAuthorized) {
      // Уже авторизован, получаем информацию
      const info = await invoke('get_user_info') as { username: string | null }
      username.value = info.username || ''
      state.value = 'connected'
    } else {
      // Запрашиваем код
      await invoke('request_code')
      state.value = 'code_required'
      ElMessage.success('Код отправлен в Telegram')
    }
  } catch (e: any) {
    error.value = String(e)
    state.value = 'idle'
  } finally {
    loading.value = false
  }
}

async function handleSubmitCode() {
  if (!code.value) {
    ElMessage.warning('Введите код')
    return
  }

  loading.value = true
  error.value = ''

  try {
    console.log('Sending code...')
    await invoke('submit_code', { code: code.value })
    console.log('Code accepted, getting user info...')
    ElMessage.success('Авторизация успешна!')

    // Получаем информацию о пользователе
    const info = await invoke('get_user_info') as { username: string | null }
    console.log('User info received:', info)
    username.value = info.username || ''
    state.value = 'connected'
  } catch (e: any) {
    console.error('Error in handleSubmitCode:', e)
    error.value = String(e)
    ElMessage.error('Ошибка: ' + String(e))
    state.value = 'error'
  } finally {
    loading.value = false
  }
}

async function handleDisconnect() {
  loading.value = true
  error.value = ''

  try {
    await invoke('disconnect')
    state.value = 'idle'
    code.value = ''
    username.value = ''
    ElMessage.success('Отключено')
  } catch (e: any) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

// Auto-connect on mount
onMounted(async () => {
  await handleConnect()
})
</script>

<style scoped>
.auth-container {
  display: flex;
  justify-content: center;
  align-items: center;
  min-height: 100vh;
  padding: 20px;
}

.auth-card {
  width: 100%;
  max-width: 400px;
}

.state-content {
  display: flex;
  flex-direction: column;
  gap: 15px;
  align-items: center;
  text-align: center;
}

.code-input {
  width: 100%;
}

.submit-btn {
  width: 100%;
}

.error-message {
  color: #f56c6c;
  font-size: 0.9rem;
  margin: 0;
}
</style>
