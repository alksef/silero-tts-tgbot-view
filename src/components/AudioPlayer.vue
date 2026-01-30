<template>
  <div class="audio-player">
    <!-- Voice info badge -->
    <div v-if="speakerName || variantName" class="voice-badge">
      <span class="speaker-name">{{ speakerName }}</span>
      <span v-if="variantName" class="variant-name">
        → {{ variantName }}
      </span>
    </div>

    <div class="player-controls">
      <!-- Play/Pause button -->
      <el-button
        :icon="isPlaying ? VideoPause : VideoPlay"
        circle
        size="small"
        @click="togglePlay"
        :disabled="!audioBuffer"
        :loading="isLoading"
      />

      <!-- Progress bar with time display -->
      <div class="player-progress">
        <span class="time-display">{{ formatTime(currentTime) }}</span>
        <el-slider
          v-model="progress"
          :show-tooltip="false"
          @change="handleSeek"
          :disabled="!audioBuffer || !totalDuration"
          class="progress-slider"
        />
        <span class="time-display">{{ formatTime(totalDuration) }}</span>
      </div>

      <!-- Download button -->
      <el-button
        :icon="Download"
        circle
        size="small"
        @click="$emit('download')"
        :disabled="!audioBuffer"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, watch, onUnmounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { VideoPlay, VideoPause, Download } from '@element-plus/icons-vue'

interface Props {
  fileId: string
  duration?: number
  localPath?: string
  speakerName?: string
  variantName?: string
}

const props = defineProps<Props>()

const emit = defineEmits<{
  download: []
}>()

let audioContext: AudioContext | null = null
let audioSource: AudioBufferSourceNode | null = null
let gainNode: GainNode | null = null
let startTime = 0
let pauseTime = 0

const isPlaying = ref(false)
const currentTime = ref(0)
const totalDuration = ref(0)
const progress = ref(0)
const audioBuffer = ref<AudioBuffer>()
const isLoading = ref(false)
let animationFrame: number | null = null

function initAudioContext() {
  if (!audioContext) {
    audioContext = new (window.AudioContext || (window as any).webkitAudioContext)()
  }
  return audioContext
}

// Convert base64 to ArrayBuffer
function base64ToArrayBuffer(base64: string): ArrayBuffer {
  const binaryString = atob(base64)
  const bytes = new Uint8Array(binaryString.length)
  for (let i = 0; i < binaryString.length; i++) {
    bytes[i] = binaryString.charCodeAt(i)
  }
  return bytes.buffer
}

// Load audio file as base64 and decode
async function loadAudio(path: string) {
  if (!path) return

  isLoading.value = true
  stopAudio()

  try {
    console.log('[AUDIO] Loading file:', path)

    const base64 = await invoke<string>('read_audio_as_base64', { filePath: path })
    console.log('[AUDIO] Base64 size:', base64.length, 'chars')

    const arrayBuffer = base64ToArrayBuffer(base64)
    console.log('[AUDIO] ArrayBuffer size:', arrayBuffer.byteLength, 'bytes')

    const ctx = initAudioContext()
    const decodedBuffer = await ctx.decodeAudioData(arrayBuffer)

    audioBuffer.value = decodedBuffer
    totalDuration.value = decodedBuffer.duration
    currentTime.value = 0
    progress.value = 0
    pauseTime = 0

    console.log('[AUDIO] Decoded successfully, duration:', decodedBuffer.duration)
  } catch (e) {
    console.error('[AUDIO] Failed to load audio:', e)
    audioBuffer.value = undefined
  } finally {
    isLoading.value = false
  }
}

function playAudio() {
  if (!audioBuffer.value || !audioContext) return

  stopAudio()

  const ctx = initAudioContext()

  // Create source
  audioSource = ctx.createBufferSource()
  audioSource.buffer = audioBuffer.value

  // Create gain node for volume control
  gainNode = ctx.createGain()

  // Connect: source -> gain -> destination
  audioSource.connect(gainNode)
  gainNode.connect(ctx.destination)

  // Start from pauseTime
  startTime = ctx.currentTime - pauseTime
  audioSource.start(0, pauseTime)

  isPlaying.value = true
  startProgressUpdate()

  audioSource.onended = () => {
    if (isPlaying.value && Math.abs(currentTime.value - totalDuration.value) < 0.1) {
      // Natural end of audio
      handleEnded()
    }
  }
}

function pauseAudio() {
  if (audioSource && audioContext) {
    const currentPos = audioContext.currentTime - startTime
    pauseTime = currentPos
    stopAudio(false)
    isPlaying.value = false
    stopProgressUpdate()
  }
}

function stopAudio(resetTime = true) {
  if (audioSource) {
    try {
      audioSource.stop()
    } catch (e) {
      // Already stopped
    }
    audioSource.disconnect()
    audioSource = null
  }
  if (resetTime) {
    pauseTime = 0
  }
}

function togglePlay() {
  if (!audioBuffer.value) return

  if (isPlaying.value) {
    pauseAudio()
  } else {
    playAudio()
  }
}

function startProgressUpdate() {
  function update() {
    if (audioContext && isPlaying.value) {
      const current = audioContext.currentTime - startTime
      currentTime.value = Math.min(current, totalDuration.value)
      progress.value = (currentTime.value / totalDuration.value) * 100
      animationFrame = requestAnimationFrame(update)
    }
  }
  animationFrame = requestAnimationFrame(update)
}

function stopProgressUpdate() {
  if (animationFrame) {
    cancelAnimationFrame(animationFrame)
    animationFrame = null
  }
}

function handleEnded() {
  isPlaying.value = false
  currentTime.value = 0
  progress.value = 0
  pauseTime = 0
  stopProgressUpdate()
}

function handleSeek(value: number) {
  if (!audioBuffer.value || !totalDuration.value) return

  const wasPlaying = isPlaying.value
  if (isPlaying.value) {
    pauseAudio()
  }

  const newTime = (value / 100) * totalDuration.value
  pauseTime = newTime
  currentTime.value = newTime
  progress.value = value

  if (wasPlaying) {
    playAudio()
  }
}

function formatTime(seconds: number): string {
  if (!seconds || !isFinite(seconds)) return '0:00'
  const mins = Math.floor(seconds / 60)
  const secs = Math.floor(seconds % 60)
  return `${mins}:${secs.toString().padStart(2, '0')}`
}

// Watch for localPath changes
watch(() => props.localPath, (newPath) => {
  console.log('[AUDIO] Path changed:', newPath)
  console.log('[AUDIO] File ID:', props.fileId)
  console.log('[AUDIO] Duration from props:', props.duration)
  if (newPath) {
    console.log('[AUDIO] Calling loadAudio...')
    loadAudio(newPath)
  } else {
    console.log('[AUDIO] Path is empty, clearing audio')
    stopAudio()
    audioBuffer.value = undefined
    totalDuration.value = 0
    currentTime.value = 0
    progress.value = 0
  }
}, { immediate: true })

// Cleanup on unmount
onUnmounted(() => {
  stopAudio()
  stopProgressUpdate()
  if (audioContext) {
    audioContext.close()
    audioContext = null
  }
})
</script>

<style scoped>
.audio-player {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  width: 100%;
  gap: 4px;
}

.voice-badge {
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: 11px;
  color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
  padding: 2px 8px;
  border-radius: 4px;
  width: fit-content;
}

.speaker-name {
  font-weight: 500;
}

.variant-name {
  color: var(--el-text-color-secondary);
}

.player-controls {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}

.player-progress {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 1;
}

.progress-slider {
  flex: 1;
}

.time-display {
  font-size: 11px;
  color: var(--el-text-color-secondary);
  min-width: 32px;
  text-align: center;
}
</style>
