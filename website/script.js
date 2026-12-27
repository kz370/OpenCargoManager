// OpenCargoManager website interactions (no dependencies)
const root = document.documentElement;
const themeBtn = document.getElementById('theme-toggle');

const SHOTS = {
  overview: {
    name: 'Overview',
    light: 'website/assets/img/shot-overview-light.webp',
    dark: 'website/assets/img/shot-overview-dark.webp',
    alt: 'OpenCargoManager Overview screen showing disk breakdown strip and biggest/stalest projects',
    caption: 'Disk breakdown across build outputs, registry cache, git cache, and toolchains — with one-click safe cleanup.',
  },
  projects: {
    name: 'Projects',
    light: 'website/assets/img/shot-projects-light.webp',
    dark: 'website/assets/img/shot-projects-dark.webp',
    alt: 'OpenCargoManager Projects table with tabs, checkboxes, wrapped paths, and Last built column',
    caption: 'Full-width project table with All / Not clean / In use / Clean / Hidden / Excluded tabs and multi-select checkboxes.',
  },
  contextmenu: {
    name: 'Right-click menu',
    light: 'website/assets/img/shot-context-menu-light.webp',
    dark: 'website/assets/img/shot-context-menu-dark.webp',
    alt: 'OpenCargoManager right-click project menu with Commands submenu showing Tauri dev, Cargo Tauri dev, build, test, clippy, and rebuild',
    caption: 'Right-click any project for quick Clean, Open with editor, and Commands submenus (Tauri dev, cargo tauri dev, check, build, test, clippy, and rebuild).',
  },
  detail: {
    name: 'Detail panel',
    light: 'website/assets/img/shot-projects-detail-light.webp',
    dark: 'website/assets/img/shot-projects-detail-dark.webp',
    alt: 'OpenCargoManager Projects view with detail panel showing auto-clean rules and item checkboxes',
    caption: 'Inspect profiles, target triples, auto-clean pins, debug size presets, and rescuable installers side by side.',
  },
  preview: {
    name: 'Preview removal',
    light: 'website/assets/img/shot-preview-light.webp',
    dark: 'website/assets/img/shot-preview-dark.webp',
    alt: 'OpenCargoManager Preview removal dialog grouped by project with Rescue files warning button',
    caption: 'Grouped removal preview with relative paths, project subtotals, deletion progress bar, and inline Rescue files button.',
  },
  rules: {
    name: 'Auto-clean rules',
    light: 'website/assets/img/shot-rules-light.webp',
    dark: 'website/assets/img/shot-rules-dark.webp',
    alt: 'OpenCargoManager Auto clean and size limits rules screen with dry-run preview',
    caption: 'Configure stale-day triggers, free-disk thresholds, and per-project size limits — then dry-run before anything is deleted.',
  },
};

let activeShot = 'overview';
const shotTabs = Array.from(document.querySelectorAll('.tour-tab'));
const shotImg = document.getElementById('shot-img');
const shotTitle = document.getElementById('shot-title');
const shotName = document.getElementById('shot-name');
const shotCaption = document.getElementById('shot-caption');

function updateShotImage() {
  if (!shotImg || !shotCaption) return;
  const entry = SHOTS[activeShot] || SHOTS.overview;
  const theme = root.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
  shotImg.src = entry[theme];
  shotImg.alt = entry.alt;
  if (shotTitle) shotTitle.textContent = `OpenCargoManager — ${entry.name}`;
  if (shotName) shotName.textContent = entry.name;
  shotCaption.textContent = entry.caption;
}

function selectShotTab(tab) {
  activeShot = tab.getAttribute('data-shot') || 'overview';
  shotTabs.forEach((t) => {
    const on = t === tab;
    t.setAttribute('aria-selected', String(on));
    t.tabIndex = on ? 0 : -1;
  });
  updateShotImage();
}

shotTabs.forEach((tab, index) => {
  tab.tabIndex = tab.getAttribute('aria-selected') === 'true' ? 0 : -1;
  tab.addEventListener('click', () => selectShotTab(tab));
  tab.addEventListener('keydown', (e) => {
    let next = null;
    if (e.key === 'ArrowDown' || e.key === 'ArrowRight') next = shotTabs[(index + 1) % shotTabs.length];
    else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') next = shotTabs[(index - 1 + shotTabs.length) % shotTabs.length];
    else if (e.key === 'Home') next = shotTabs[0];
    else if (e.key === 'End') next = shotTabs[shotTabs.length - 1];
    if (!next) return;
    e.preventDefault();
    selectShotTab(next);
    next.focus();
  });
});

// Theme toggle with persistence + system preference fallback
function getPreferredTheme() {
  const saved = localStorage.getItem('ocm-site-theme');
  if (saved === 'light' || saved === 'dark') return saved;
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function applyTheme(theme) {
  root.setAttribute('data-theme', theme);
  localStorage.setItem('ocm-site-theme', theme);
  updateShotImage();
}

applyTheme(getPreferredTheme());

themeBtn?.addEventListener('click', () => {
  const next = root.getAttribute('data-theme') === 'dark' ? 'light' : 'dark';
  applyTheme(next);
});

// "My projects" dropdown in nav
const projectsBtn = document.getElementById('projects-btn');
const projectsMenu = document.getElementById('projects-menu');

function closeProjectsMenu() {
  if (!projectsBtn || !projectsMenu) return;
  projectsBtn.setAttribute('aria-expanded', 'false');
  projectsMenu.hidden = true;
}

projectsBtn?.addEventListener('click', (e) => {
  e.stopPropagation();
  if (!projectsMenu) return;
  const open = projectsBtn.getAttribute('aria-expanded') === 'true';
  projectsBtn.setAttribute('aria-expanded', String(!open));
  projectsMenu.hidden = open;
});

document.addEventListener('click', (e) => {
  if (projectsMenu && !projectsMenu.hidden && !e.target.closest('#nav-projects')) {
    closeProjectsMenu();
  }
});

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') closeProjectsMenu();
});

// Interactive toggle preview in hero
const rows = document.querySelectorAll('#mock-list .mock-row:not(.locked)');
const summaryEl = document.getElementById('selected-summary');

function updateSelectedTotal() {
  let total = 0;
  let count = 0;
  rows.forEach((row) => {
    if (row.getAttribute('data-checked') === 'true') {
      total += parseFloat(row.getAttribute('data-bytes') || '0');
      count += 1;
    }
  });
  if (summaryEl) {
    summaryEl.textContent = count === 0 ? 'None selected' : `${total.toFixed(1)} GB selected`;
  }
}

rows.forEach((row) => {
  const btn = row.querySelector('.toggle');
  const toggleRow = () => {
    const next = row.getAttribute('data-checked') !== 'true';
    row.setAttribute('data-checked', String(next));
    if (btn) {
      btn.classList.toggle('on', next);
      btn.setAttribute('aria-checked', String(next));
    }
    updateSelectedTotal();
  };
  row.addEventListener('click', toggleRow);
});

// Copy CLI commands
const copyBtn = document.getElementById('copy-cli');
const copyLabel = document.getElementById('copy-label');
const cliCode = document.getElementById('cli-commands');

copyBtn?.addEventListener('click', async () => {
  if (!cliCode || !copyLabel) return;
  try {
    await navigator.clipboard.writeText(cliCode.innerText.trim());
    copyLabel.textContent = 'Copied';
    setTimeout(() => {
      copyLabel.textContent = 'Copy commands';
    }, 1800);
  } catch {
    copyLabel.textContent = 'Copy failed';
  }
});
