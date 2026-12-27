// Theme toggle with persistence + system preference fallback
const root = document.documentElement;
const themeBtn = document.getElementById('theme-toggle');

function getPreferredTheme() {
  const saved = localStorage.getItem('ocm-site-theme');
  if (saved === 'light' || saved === 'dark') return saved;
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function applyTheme(theme) {
  root.setAttribute('data-theme', theme);
  localStorage.setItem('ocm-site-theme', theme);
}

applyTheme(getPreferredTheme());

themeBtn?.addEventListener('click', () => {
  const next = root.getAttribute('data-theme') === 'dark' ? 'light' : 'dark';
  applyTheme(next);
});

// "My projects" dropdown in nav (matches OpenLocalServer)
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
