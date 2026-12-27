/* Compact "More from me" strip & shared project list. Self-contained and reusable.
 *
 * To use on another site:
 *   1. Copy this whole folder (more-projects/) anywhere on that site.
 *   2. Put <div data-more-projects data-current="OpenLocalDictation"></div> where
 *      the strip should appear.
 *   3. Optionally put <div data-more-projects-menu data-current="OpenLocalDictation"></div>
 *      inside a header dropdown to reuse the exact same list.
 *   4. Add <script src="path/to/more-projects/more-projects.js" defer></script>.
 *
 * data-current  repo name of the site it is on; that project is left out of the list.
 * data-title    optional label override (defaults to "More from me").
 *
 * Styles are injected by this file and read the host site's CSS variables
 * (--bg, --surface, --fg, --fg-muted, --primary, --line, --radius-lg, --sans)
 * with dark fallbacks, so it works on a site that defines none of them.
 * Icons are resolved next to this script, so the folder can be moved freely.
 *
 * To add a project: append one object to PROJECTS and drop its webp icon in
 * this folder. Keep GitHub-hosted names exact. */
(function () {
  "use strict";

  var MAX_STRIP_ITEMS = 4;
  var ALL_PROJECTS_URL = "https://github.com/kz370?tab=repositories";

  var PROJECTS = [
    {
      repo: "OpenLocalServer",
      name: "Open Local Server",
      tagline: "Local Windows dev servers and databases",
      icon: "open-local-server.webp",
      site: "https://kz370.github.io/OpenLocalServer/",
      github: "https://github.com/kz370/OpenLocalServer",
    },
    {
      repo: "OpenLocalDictation",
      name: "Open Local Dictation",
      tagline: "Offline Whisper voice typing for Windows",
      icon: "open-local-dictation.webp",
      site: "https://kz370.github.io/OpenLocalDictation/",
      github: "https://github.com/kz370/OpenLocalDictation",
    },
    {
      repo: "OpenLocalAssistant",
      name: "Open Local Assistant",
      tagline: "Private local AI chat and voice",
      icon: "open-local-assistant.webp",
      site: "https://kz370.github.io/OpenLocalAssistant/",
      github: "https://github.com/kz370/OpenLocalAssistant",
    },
  ];

  var script = document.currentScript;
  var base = script && script.src ? script.src.replace(/[^/]*$/, "") : "";

  var CSS = [
    ".omp{padding-block:28px;border-top:1px solid var(--line,rgba(255,255,255,.1))}",
    ".omp__wrap{width:min(100% - 40px,var(--maxw,1140px));margin-inline:auto;font-family:var(--sans,system-ui,sans-serif);color:var(--fg,#f1f3f3);display:flex;align-items:center;gap:14px 20px;flex-wrap:wrap}",
    ".omp__label{font-size:12px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:var(--fg-muted,#a3adad);white-space:nowrap;flex:none}",
    ".omp__list{display:flex;align-items:stretch;gap:6px;flex-wrap:wrap;flex:1;min-width:0}",
    ".omp__item{display:flex;align-items:center;gap:10px;min-height:44px;padding:6px 10px;border-radius:10px;color:var(--fg,#f1f3f3);text-decoration:none;transition:background-color .14s ease;min-width:0;max-width:100%}",
    ".omp__item:hover{background:var(--surface,rgba(255,255,255,.06))}",
    ".omp__item:focus-visible{outline:2px solid var(--primary,#5fd4b0);outline-offset:2px}",
    ".omp__icon{width:32px;height:32px;border-radius:8px;flex:none;object-fit:contain}",
    ".omp__text{display:flex;flex-direction:column;gap:1px;min-width:0}",
    ".omp__name{font-size:13.5px;font-weight:600;line-height:1.25;letter-spacing:-.01em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}",
    ".omp__tagline{font-size:12px;line-height:1.3;color:var(--fg-muted,#a3adad);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}",
    ".omp__all{display:inline-flex;align-items:center;gap:4px;min-height:44px;padding:6px 10px;border-radius:10px;font-size:12.5px;font-weight:600;color:var(--primary,#5fd4b0);text-decoration:none;white-space:nowrap;transition:background-color .14s ease}",
    ".omp__all:hover{background:var(--surface,rgba(255,255,255,.06))}",
    ".omp__all:focus-visible{outline:2px solid var(--primary,#5fd4b0);outline-offset:2px}",
    "@media (max-width:640px){.omp__wrap{width:min(100% - 32px,var(--maxw,1140px));flex-direction:column;align-items:stretch;gap:8px}.omp__list{flex-direction:column;gap:2px}.omp__item{width:100%;padding:8px 10px;min-height:48px}.omp__all{align-self:flex-start}}",
    "@media (prefers-reduced-motion:reduce){.omp__item,.omp__all{transition:none}}",
  ].join("\n");

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    return node;
  }

  function filteredProjects(currentRaw) {
    var current = (currentRaw || "").toLowerCase();
    return PROJECTS.filter(function (p) {
      return p.repo.toLowerCase() !== current;
    });
  }

  function projectHref(p) {
    return p.site || p.github;
  }

  function renderStrip(mount) {
    var all = filteredProjects(mount.dataset.current);
    if (!all.length) return;
    var visible = all.slice(0, MAX_STRIP_ITEMS);

    var wrap = el("div", "omp__wrap");
    wrap.appendChild(el("span", "omp__label", mount.dataset.title || "More from me"));

    var list = el("div", "omp__list");
    visible.forEach(function (p) {
      var a = el("a", "omp__item");
      a.href = projectHref(p);
      a.target = "_blank";
      a.rel = "noopener noreferrer";

      var img = el("img", "omp__icon");
      img.src = base + p.icon;
      img.alt = "";
      img.width = 32;
      img.height = 32;
      img.loading = "lazy";

      var text = el("span", "omp__text");
      text.appendChild(el("span", "omp__name", p.name));
      if (p.tagline) {
        text.appendChild(el("span", "omp__tagline", p.tagline));
      }

      a.appendChild(img);
      a.appendChild(text);
      list.appendChild(a);
    });

    if (all.length > MAX_STRIP_ITEMS) {
      var more = el("a", "omp__all", "All projects →");
      more.href = ALL_PROJECTS_URL;
      more.target = "_blank";
      more.rel = "noopener noreferrer";
      list.appendChild(more);
    }

    wrap.appendChild(list);
    mount.classList.add("omp");
    mount.appendChild(wrap);
  }

  function renderMenu(menu) {
    var all = filteredProjects(menu.dataset.current);
    menu.textContent = "";
    all.forEach(function (p) {
      var a = document.createElement("a");
      a.href = projectHref(p);
      a.target = "_blank";
      a.rel = "noopener noreferrer";

      var img = document.createElement("img");
      img.src = base + p.icon;
      img.alt = "";
      img.width = 24;
      img.height = 24;
      img.loading = "lazy";

      var span = document.createElement("span");
      span.textContent = p.name;

      a.appendChild(img);
      a.appendChild(span);
      menu.appendChild(a);
    });
  }

  // Expose read-only copy so host pages can inspect the same catalog if needed.
  window.MORE_PROJECTS_DATA = PROJECTS.map(function (p) {
    return Object.assign({}, p, { iconUrl: base + p.icon, href: projectHref(p) });
  });

  function init() {
    var strips = document.querySelectorAll("[data-more-projects]");
    var menus = document.querySelectorAll("[data-more-projects-menu]");
    if (!strips.length && !menus.length) return;

    if (strips.length) {
      var style = document.createElement("style");
      style.textContent = CSS;
      document.head.appendChild(style);
      Array.prototype.forEach.call(strips, renderStrip);
    }
    Array.prototype.forEach.call(menus, renderMenu);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
