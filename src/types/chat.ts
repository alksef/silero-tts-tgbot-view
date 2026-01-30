export interface ChatMessage {
  id: number
  text?: string
  from_bot: boolean
  timestamp: number
  media?: MediaAttachment
}

export interface MediaAttachment {
  media_type: string  // 'voice' | 'document' | 'photo'
  file_id: string
  file_name?: string
  duration?: number  // seconds for voice
  mime_type?: string
  local_path?: string
  // Voice info fields (for cached audio)
  speaker_name?: string
  variant_name?: string
}

export interface ChatEmits {
  playAudio: (fileId: string) => void
  download: (fileId: string) => void
  disconnect: () => void
}

export interface SpeakerInfo {
  name: string
  variants: string[]
}

export interface SpeakersParseResult {
  success: boolean
  message: string
  speakers_count: number
  file_path?: string
  errors: string[]
}

// New UI types
export interface VariantInfo {
  code: string
  name: string
}

export interface SpeakerJsonInfo {
  code: string
  name: string
  variants: VariantInfo[]
}

export interface PresetButton {
  speaker_name: string
  variant_key: string
  variant_name: string
}

export interface DataConfig {
  buttons: PresetButton[]
  last_variant?: string
}

export interface VoiceResult {
  file_id: string
  msg_id: number
  duration?: number
  mime_type: string
}

// Cache metadata types
export interface VoiceRequestInfo {
  speaker_code: string
  speaker_name: string
  variant_code: string
  variant_name: string
  text: string
}

export interface CachedAudioMetadata {
  speaker_code: string
  speaker_name: string
  variant_code: string
  variant_name: string
  msg_id: number
  file_id: string
  duration?: number
  cached_at: number
  text?: string
}

export interface CachedAudioEntry {
  filename: string
  local_path: string
  metadata: CachedAudioMetadata
}

export interface CleanupResult {
  removed_count: number
  message: string
}
