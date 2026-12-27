<script lang="ts">
  export type IconName =
    | 'scan'
    | 'stop'
    | 'clean'
    | 'trash'
    | 'plus'
    | 'folder'
    | 'folderPlus'
    | 'x'
    | 'check'
    | 'eye'
    | 'archive'
    | 'settings'
    | 'search'
    | 'power'
    | 'arrowRight'
    | 'chevronDown'
    | 'chevronRight'
    | 'copy'
    | 'alert'
    | 'globe'
    | 'lock'
    | 'clock'
    | 'overview'
    | 'projects'
    | 'cache'
    | 'tools'
    | 'history'
    | 'sparkle'
    | 'rules'
    | 'pin'
    | 'refreshAll'
    | 'eyeOff'
    | 'ban'
    | 'terminal'
    | 'code'
    | 'sun'
    | 'moon'
    | 'monitor'
    | 'play';

  let { name, size = 14 }: { name: IconName; size?: number } = $props();
</script>

<svg
  viewBox="0 0 16 16"
  width={size}
  height={size}
  fill="none"
  stroke="currentColor"
  stroke-width="1.6"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  style="flex-shrink: 0; display: block;"
>
  {#if name === 'scan'}
    <path d="M13.5 8a5.5 5.5 0 11-1.6-3.9" />
    <path d="M13.5 2.5v3h-3" />
  {:else if name === 'stop'}
    <rect x="4" y="4" width="8" height="8" rx="1.2" />
  {:else if name === 'clean' || name === 'sparkle'}
    <path d="M8 2l1.2 3.5L12.7 6.7 9.2 7.9 8 11.4 6.8 7.9 3.3 6.7l3.5-1.2L8 2z" />
    <path d="M12.5 11l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5.5-1.5z" />
  {:else if name === 'trash'}
    <path d="M2.8 4.2h10.4" />
    <path d="M6 4.2V2.8h4v1.4" />
    <path d="M4.2 4.2l.7 9h6.2l.7-9" />
  {:else if name === 'plus'}
    <path d="M8 3v10M3 8h10" />
  {:else if name === 'folder'}
    <path d="M2 4.5a1 1 0 011-1h3.2l1.3 1.5H13a1 1 0 011 1v6.2a1 1 0 01-1 1H3a1 1 0 01-1-1V4.5z" />
  {:else if name === 'folderPlus'}
    <path d="M2 4.5a1 1 0 011-1h3.2l1.3 1.5H13a1 1 0 011 1v6.2a1 1 0 01-1 1H3a1 1 0 01-1-1V4.5z" />
    <path d="M8 7v3.6M6.2 8.8h3.6" />
  {:else if name === 'x'}
    <path d="M4 4l8 8M12 4l-8 8" />
  {:else if name === 'check'}
    <path d="M3.2 8.4l3 3 6.6-6.6" />
  {:else if name === 'eye'}
    <path d="M1.8 8S4.2 3.8 8 3.8 14.2 8 14.2 8 11.8 12.2 8 12.2 1.8 8 1.8 8z" />
    <circle cx="8" cy="8" r="1.8" />
  {:else if name === 'archive'}
    <rect x="2.2" y="2.8" width="11.6" height="3" rx="0.8" />
    <path d="M3.4 5.8v6.4a1 1 0 001 1h7.2a1 1 0 001-1V5.8" />
    <path d="M6.4 8.6h3.2" />
  {:else if name === 'settings'}
    <circle cx="8" cy="8" r="2.2" />
    <path d="M8 2v1.5M8 12.5V14M2 8h1.5M12.5 8H14M3.8 3.8l1.1 1.1M11.1 11.1l1.1 1.1M12.2 3.8l-1.1 1.1M4.9 11.1l-1.1 1.1" />
  {:else if name === 'search'}
    <circle cx="7.2" cy="7.2" r="4.2" />
    <path d="M10.4 10.4l3.1 3.1" />
  {:else if name === 'power'}
    <path d="M8 2.4v4.4" />
    <path d="M4.6 4.2a5.2 5.2 0 106.8 0" />
  {:else if name === 'arrowRight'}
    <path d="M3 8h10M9 4l4 4-4 4" />
  {:else if name === 'chevronDown'}
    <path d="M4 6l4 4 4-4" />
  {:else if name === 'chevronRight'}
    <path d="M6 4l4 4-4 4" />
  {:else if name === 'copy'}
    <rect x="5.5" y="5.5" width="7.5" height="7.5" rx="1.2" />
    <path d="M10.5 5.5V4a1.2 1.2 0 00-1.2-1.2H4A1.2 1.2 0 002.8 4v5.3A1.2 1.2 0 004 10.5h1.5" />
  {:else if name === 'alert'}
    <path d="M8 2.4l6 10.8H2L8 2.4z" />
    <path d="M8 6.5v3" />
    <circle cx="8" cy="11.2" r="0.6" fill="currentColor" stroke="none" />
  {:else if name === 'globe'}
    <circle cx="8" cy="8" r="5.5" />
    <ellipse cx="8" cy="8" rx="2.3" ry="5.5" />
    <path d="M2.8 8h10.4" />
  {:else if name === 'lock'}
    <rect x="3.5" y="7" width="9" height="6.2" rx="1.2" />
    <path d="M5.5 7V5a2.5 2.5 0 015 0v2" />
  {:else if name === 'clock'}
    <circle cx="8" cy="8" r="5.5" />
    <path d="M8 5v3.2l2.2 1.3" />
  {:else if name === 'overview'}
    <rect x="2" y="2" width="5" height="5" rx="1.1" />
    <rect x="9" y="2" width="5" height="3.2" rx="1.1" />
    <rect x="9" y="7.2" width="5" height="6.8" rx="1.1" />
    <rect x="2" y="9" width="5" height="5" rx="1.1" />
  {:else if name === 'projects'}
    <path d="M2 4.5a1 1 0 011-1h3.2l1.3 1.5H13a1 1 0 011 1v6.2a1 1 0 01-1 1H3a1 1 0 01-1-1V4.5z" />
  {:else if name === 'cache'}
    <ellipse cx="8" cy="4" rx="5.5" ry="2" />
    <path d="M2.5 4v8c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2V4" />
    <path d="M2.5 8c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2" />
  {:else if name === 'tools'}
    <path d="M10.5 2.5a3.5 3.5 0 00-3.2 4.9L2.8 11.9a1.4 1.4 0 002 2l4.5-4.5a3.5 3.5 0 004.9-3.2L12 8.4l-2.4-.5L9 5.5l1.5-3z" />
  {:else if name === 'history'}
    <circle cx="8" cy="8" r="5.5" />
    <path d="M8 5v3.2l2.2 1.3" />
  {:else if name === 'rules'}
    <path d="M2.5 4h11M2.5 8h7M2.5 12h9" />
    <circle cx="12.5" cy="8" r="1.4" />
  {:else if name === 'pin'}
    <path d="M9.5 2.5l4 4-1.5 1.5-1-.3-2.5 2.5.3 1-1.3 1.3-2.5-2.5-2.5 2.5 2.5-2.5-2.5-2.5L3.6 6.5l1 .3 2.5-2.5-.3-1 1.5-1.5z" />
  {:else if name === 'refreshAll'}
    <path d="M13.5 7.5A5.5 5.5 0 004 3.7L2.5 5.2" />
    <path d="M2.5 2.5v2.7h2.7" />
    <path d="M2.5 8.5a5.5 5.5 0 009.5 3.8l1.5-1.5" />
    <path d="M13.5 13.5v-2.7h-2.7" />
  {:else if name === 'eyeOff'}
    <path d="M2 2l12 12" />
    <path d="M6.7 6.8a1.8 1.8 0 002.5 2.5" />
    <path d="M4.3 4.8A8 8 0 001.8 8s2.4 4.2 6.2 4.2c1.2 0 2.2-.3 3.1-.8M10.8 4.4A6.7 6.7 0 0114.2 8s-.9 1.6-2.5 2.8" />
  {:else if name === 'ban'}
    <circle cx="8" cy="8" r="5.5" />
    <path d="M4.1 4.1l7.8 7.8" />
  {:else if name === 'terminal'}
    <path d="M3 4.5l3.5 3.5L3 11.5M8 11.5h5" />
  {:else if name === 'code'}
    <path d="M5.5 4.5L2 8l3.5 3.5M10.5 4.5L14 8l-3.5 3.5M9 3L7 13" />
  {:else if name === 'sun'}
    <circle cx="8" cy="8" r="2.8" />
    <path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M12.6 3.4l-1.1 1.1M4.5 11.5l-1.1 1.1" />
  {:else if name === 'moon'}
    <path d="M13.2 9.8A5.5 5.5 0 016.2 2.8a5.5 5.5 0 107 7z" />
  {:else if name === 'monitor'}
    <rect x="2" y="2.8" width="12" height="8.2" rx="1.2" />
    <path d="M5.5 13.2h5M8 11v2.2" />
  {:else if name === 'play'}
    <path d="M4.2 2.8l8.8 5.2-8.8 5.2V2.8z" />
  {/if}
</svg>
