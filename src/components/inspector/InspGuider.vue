<script>
const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B']

// bit i = interval i above the root
const toMask = intervals => intervals.reduce((m, i) => m | (1 << i), 0)
const SCALES = [
  { name: 'Minor', mask: toMask([0, 2, 3, 5, 7, 8, 10]) },
  { name: 'Major', mask: toMask([0, 2, 4, 5, 7, 9, 11]) },
  { name: 'Dorian', mask: toMask([0, 2, 3, 5, 7, 9, 10]) },
  { name: 'Phrygian', mask: toMask([0, 1, 3, 5, 7, 8, 10]) },
  { name: 'Lydian', mask: toMask([0, 2, 4, 6, 7, 9, 11]) },
  { name: 'Mixolydian', mask: toMask([0, 2, 4, 5, 7, 9, 10]) },
  { name: 'Harmonic Minor', mask: toMask([0, 2, 3, 5, 7, 8, 11]) },
  { name: 'Minor Pentatonic', mask: toMask([0, 3, 5, 7, 10]) },
  { name: 'Major Pentatonic', mask: toMask([0, 2, 4, 7, 9]) },
  { name: 'Off (pass through)', mask: 0 },
]

export default {
  props: {
    device: Object
  },
  data() {
    return {
      NOTE_NAMES,
      SCALES,
      root: this.device.root,
      intervals: this.device.intervals,
      snap: this.device.snap,
      mono: this.device.mono,
      timer: null,
    }
  },
  computed: {
    scaleName: vm => SCALES.find(s => s.mask === vm.intervals)?.name || 'Custom',
    notes: vm => [...Array(12).keys()]
      .filter(i => vm.intervals & (1 << i))
      .map(i => NOTE_NAMES[(vm.root + i) % 12])
      .join(' '),
  },
  watch: {
    device () {
      this.syncFromDevice()
    }
  },
  mounted () {
    // the scale can change from incoming scale messages; refresh while the inspector is open
    this.timer = setInterval(this.refresh, 1000)
  },
  beforeUnmount () {
    clearInterval(this.timer)
  },
  methods: {
    syncFromDevice () {
      this.root = this.device.root
      this.intervals = this.device.intervals
      this.snap = this.device.snap
      this.mono = this.device.mono
    },
    async refresh () {
      const data = await this.$store.graph.getDevice(this.device.id)
      if (data) {
        Object.assign(this.device, { root: data.root, intervals: data.intervals, snap: data.snap, mono: data.mono })
        this.syncFromDevice()
      }
    },
    onScale (evt) {
      const mask = Number(evt.target.value)
      if (mask >= 0) {
        this.intervals = mask
        this.update()
      }
    },
    update () {
      const settings = { root: this.root, intervals: this.intervals, snap: this.snap, mono: this.mono }
      this.$store.graph.setDeviceData(this.device.id, 'settings', settings)
    }
  }
}
</script>

<template>
  <div class="font-lighter mt-1rem mb-025rem">
    Root
  </div>
  <select v-model="root" class="select" @change="update">
    <option v-for="(name, i) in NOTE_NAMES" :key="i" :value="i">{{ name }}</option>
  </select>
  <div class="font-lighter mt-1rem mb-025rem">
    Scale
  </div>
  <select class="select" :value="SCALES.some(s => s.mask === intervals) ? intervals : -1" @change="onScale">
    <option v-for="s in SCALES" :key="s.name" :value="s.mask">{{ s.name }}</option>
    <option :value="-1" disabled>Custom</option>
  </select>
  <div class="font-lighter mt-1rem mb-025rem">
    Out-of-scale notes
  </div>
  <select v-model="snap" class="select" @change="update">
    <option value="down">Move down</option>
    <option value="up">Move up</option>
    <option value="nearest">Nearest (ties down)</option>
  </select>
  <div class="font-lighter mt-1rem mb-025rem">
    Mono
  </div>
  <label class="flex gap-8" style="align-items: center">
    <input v-model="mono" type="checkbox" @change="update">
    <span>One note at a time (release brings back the older held key)</span>
  </label>
  <div class="font-lighter mt-1rem">
    Now: {{ NOTE_NAMES[root] }} {{ scaleName }}
  </div>
  <div class="mt-025rem">
    {{ notes || 'all notes pass' }}
  </div>
  <div class="font-lighter mt-1rem" style="font-size: 0.85em">
    Scale messages on the Scale input: channel 16, CC 118 root, CC 119 intervals 0-5, CC 120 intervals 6-11 (applies).
  </div>
</template>

<style scoped>
</style>
