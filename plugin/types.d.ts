export type EaselDrawing = {
  width: number
  height: number
  lines: { t: string; fg?: string; bg?: string; b?: boolean }[][]
}

declare module 'claude-code' {
  interface PluginState {
    trend: { easel: StateFamily<EaselDrawing[]> }
  }
}
