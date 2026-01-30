<template>
  <div class="voice-presets">
    <!-- Header with Load Speakers button -->
    <div class="presets-header">
      <el-tooltip content="Загрузить голоса через бота" placement="bottom">
        <el-button
          :icon="Download"
          circle
          size="small"
          @click="handleLoadSpeakers"
          :loading="loadingSpeakers"
          type="success"
        />
      </el-tooltip>
      <span class="presets-title">Голоса</span>
    </div>

    <!-- Warning if speakers.json not found -->
    <el-alert
      v-if="!speakersLoaded"
      type="warning"
      :closable="false"
      show-icon
      class="speakers-warning"
    >
      ⚠️ Сначала загрузите голоса через бота (кнопка выше)
    </el-alert>

    <!-- Speaker selection -->
    <template v-if="speakersLoaded">
      <!-- Speaker name select -->
      <el-select
        v-model="selectedSpeakerName"
        placeholder="Выберите спикера"
        @change="handleSpeakerChange"
        :disabled="!speakersLoaded"
        class="speaker-select"
      >
        <el-option
          v-for="speaker in speakers"
          :key="speaker.name"
          :label="speaker.name"
          :value="speaker.name"
        />
      </el-select>

      <!-- Variant select -->
      <el-select
        v-model="selectedVariantKey"
        placeholder="Выберите вариант"
        @change="handleVariantChange"
        :disabled="!selectedSpeakerName"
        class="variant-select"
      >
        <el-option
          v-for="variant in currentVariants"
          :key="variant.code"
          :label="variant.name"
          :value="variant.code"
        />
      </el-select>

      <!-- Add preset button -->
      <el-button
        :icon="Plus"
        @click="handleAddPreset"
        :disabled="!canAddPreset"
        type="primary"
        size="small"
        circle
      />
    </template>

    <!-- Presets grid -->
    <div v-if="presets.length > 0" class="presets-grid">
      <div
        v-for="(preset, index) in presets"
        :key="index"
        class="preset-item"
        :class="{ active: isPresetActive(preset) }"
        @click="handleSelectPreset(preset)"
      >
        <div class="preset-speaker">{{ preset.speaker_name }}</div>
        <div class="preset-variant">{{ preset.variant_name }}</div>
        <el-button
          :icon="Delete"
          size="small"
          circle
          text
          class="preset-delete"
          @click.stop="handleDeletePreset(index)"
        />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Download, Plus, Delete } from '@element-plus/icons-vue'
import type { SpeakerJsonInfo, PresetButton, DataConfig, VariantInfo } from '../types/chat'

const emit = defineEmits<{
  voiceChanged: [{ speakerCode: string; speakerName: string; variantKey: string; variantName: string }]
}>()

// State
const speakers = ref<SpeakerJsonInfo[]>([])
const presets = ref<PresetButton[]>([])
const lastVariant = ref<string>()
const selectedSpeakerName = ref<string>()
const selectedVariantKey = ref<string>()
const loadingSpeakers = ref(false)
const speakersLoaded = ref(false)

// Computed
const currentVariants = computed((): VariantInfo[] => {
  if (!selectedSpeakerName.value) return []
  const speaker = speakers.value.find(s => s.name === selectedSpeakerName.value)
  return speaker?.variants || []
})

const canAddPreset = computed(() => {
  return selectedSpeakerName.value && selectedVariantKey.value
})

// Methods
async function loadDataConfig() {
  try {
    const config = await invoke<DataConfig>('read_data_config_cmd')
    presets.value = config.buttons
    lastVariant.value = config.last_variant

    // Select last variant if exists AND not already selected
    if (lastVariant.value && !selectedVariantKey.value) {
      const preset = presets.value.find(p => p.variant_key === lastVariant.value)
      if (preset) {
        selectedSpeakerName.value = preset.speaker_name
        selectedVariantKey.value = preset.variant_key
      }
    }
  } catch (e) {
    console.error('Failed to load config:', e)
  }
}

async function loadSpeakers() {
  try {
    const data = await invoke<SpeakerJsonInfo[]>('read_speakers')
    speakers.value = data
    speakersLoaded.value = true
    console.log('[SPEAKERS] Loaded:', data.length, 'speakers')
  } catch (e) {
    console.error('Failed to load speakers:', e)
    speakersLoaded.value = false
    ElMessage.error('speakers.json не найден. Сначала загрузите голоса.')
  }
}

async function handleLoadSpeakers() {
  loadingSpeakers.value = true
  try {
    const result = await invoke<{ success: boolean; message: string; speakers_count: number }>('parse_speakers')
    if (result.success) {
      ElMessage.success(`Загружено ${result.speakers_count} спикеров`)
      await loadSpeakers()
    } else {
      ElMessage.warning(result.message)
    }
  } catch (e) {
    console.error('Failed to parse speakers:', e)
    ElMessage.error('Не удалось загрузить голоса: ' + String(e))
  } finally {
    loadingSpeakers.value = false
  }
}

function handleSpeakerChange() {
  selectedVariantKey.value = undefined
}

function handleVariantChange() {
  if (selectedSpeakerName.value && selectedVariantKey.value) {
    const speaker = speakers.value.find(s => s.name === selectedSpeakerName.value)
    const variant = speaker?.variants.find(v => v.code === selectedVariantKey.value)
    if (variant && speaker) {
      emit('voiceChanged', {
        speakerCode: speaker.code,
        speakerName: selectedSpeakerName.value,
        variantKey: variant.code,
        variantName: variant.name,
      })
    }
  }
}

async function handleAddPreset() {
  if (!selectedSpeakerName.value || !selectedVariantKey.value) return

  const speaker = speakers.value.find(s => s.name === selectedSpeakerName.value)
  const variant = speaker?.variants.find(v => v.code === selectedVariantKey.value)
  if (!variant) return

  try {
    await invoke('save_preset', {
      speakerName: selectedSpeakerName.value,
      variantKey: variant.code,
      variantName: variant.name,
    })
    await loadDataConfig()
    ElMessage.success('Пресет добавлен')
  } catch (e) {
    console.error('Failed to save preset:', e)
    ElMessage.error('Не удалось сохранить пресет')
  }
}

async function handleDeletePreset(index: number) {
  try {
    await ElMessageBox.confirm('Удалить этот пресет?', 'Подтверждение', {
      type: 'warning',
    })
    await invoke('remove_preset', { index })
    await loadDataConfig()
    ElMessage.success('Пресет удалён')
  } catch (e) {
    if (e !== 'cancel') {
      console.error('Failed to delete preset:', e)
      ElMessage.error('Не удалось удалить пресет')
    }
  }
}

function handleSelectPreset(preset: PresetButton) {
  selectedSpeakerName.value = preset.speaker_name
  selectedVariantKey.value = preset.variant_key
  const speaker = speakers.value.find(s => s.name === preset.speaker_name)
  emit('voiceChanged', {
    speakerCode: speaker?.code || '',
    speakerName: preset.speaker_name,
    variantKey: preset.variant_key,
    variantName: preset.variant_name,
  })
}

function isPresetActive(preset: PresetButton) {
  return preset.speaker_name === selectedSpeakerName.value &&
         preset.variant_key === selectedVariantKey.value
}

// Lifecycle
onMounted(async () => {
  await loadSpeakers()
  await loadDataConfig()
})

// Watch for voice changes from parent
watch([selectedSpeakerName, selectedVariantKey], () => {
  if (selectedSpeakerName.value && selectedVariantKey.value) {
    handleVariantChange()
  }
})

// Expose methods for parent
defineExpose({
  getSelectedVoice: () => {
    const speaker = speakers.value.find(s => s.name === selectedSpeakerName.value)
    const variant = speaker?.variants.find(v => v.code === selectedVariantKey.value)
    return {
      speakerCode: speaker?.code,
      speakerName: selectedSpeakerName.value,
      variantKey: selectedVariantKey.value,
      variantName: variant?.name,
    }
  },
})
</script>

<style scoped>
.voice-presets {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.presets-header {
  display: flex;
  align-items: center;
  gap: 8px;
}

.presets-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.speakers-warning {
  font-size: 12px;
}

.speaker-select,
.variant-select {
  width: 100%;
}

.presets-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
  gap: 8px;
  max-height: 200px;
  overflow-y: auto;
}

.preset-item {
  position: relative;
  padding: 8px;
  border: 1px solid var(--el-border-color);
  border-radius: 8px;
  cursor: pointer;
  transition: all 0.2s;
  background: var(--el-fill-color-blank);
}

.preset-item:hover {
  border-color: var(--el-color-primary);
  background: var(--el-fill-color-light);
}

.preset-item.active {
  border-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}

.preset-speaker {
  font-size: 12px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.preset-variant {
  font-size: 11px;
  color: var(--el-text-color-secondary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.preset-delete {
  position: absolute;
  top: 2px;
  right: 2px;
  opacity: 0;
  transition: opacity 0.2s;
}

.preset-item:hover .preset-delete {
  opacity: 1;
}
</style>
