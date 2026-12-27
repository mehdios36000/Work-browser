/// Vimium-style Keyboard Link Hints engine (toggled by tapping `Control`).
///
/// Runs only in the top frame, isolates all UI inside a Shadow DOM host, uses prefix-free
/// home-row-first labels, and intercepts keydown/keypress/keyup in the capture phase while
/// active so site shortcuts (e.g. YouTube's `f`, `k`, `j`, `l`, `m`, `c`) never fire.
pub const LINK_HINTS_JS: &str = r#"
(() => {
  if (window !== window.top) return;
  if (window.__wbLinkHintsInstalled) return;
  window.__wbLinkHintsInstalled = true;

  if (typeof window.__wbLinkHintsEnabled === 'undefined') {
    window.__wbLinkHintsEnabled = true;
  }

  const HOST_ID = 'wb-link-hints-host';
  const HINT_CHARS = 'sadfjklewcmpgh';
  const MAX_HINTS = 500;
  const TAP_MAX_MS = 800;
  const INTERACTIVE_SELECTOR = [
    'a[href]',
    'button',
    'input:not([type="hidden"])',
    'textarea',
    'select',
    'summary',
    'video',
    'label[for]',
    '[role="button"]',
    '[role="link"]',
    '[role="tab"]',
    '[role="menuitem"]',
    '[role="menuitemcheckbox"]',
    '[role="menuitemradio"]',
    '[role="option"]',
    '[role="checkbox"]',
    '[role="radio"]',
    '[role="switch"]',
    '[role="combobox"]',
    '[role="searchbox"]',
    '[role="textbox"]',
    '[role="treeitem"]',
    '[onclick]',
    '[contenteditable="true"]',
    '[contenteditable=""]',
    '[tabindex]:not([tabindex="-1"])',
  ].join(',');

  let active = false;
  let typed = '';
  let entries = [];
  let hostEl = null;
  let shadowRoot = null;
  let hudEl = null;
  let hudTypedEl = null;
  let hudCountEl = null;
  let openScrollX = 0;
  let openScrollY = 0;

  let ctrlTapArmed = false;
  let ctrlDownAt = 0;

  function generateHints(count) {
    if (count <= 0) return [];
    const queue = [''];
    while (queue.length < count) {
      const prefix = queue.shift();
      for (let i = 0; i < HINT_CHARS.length; i++) {
        queue.push(prefix + HINT_CHARS[i]);
      }
    }
    return queue.slice(0, count);
  }

  function isTextEditable(el) {
    if (!el) return false;
    const tag = el.tagName;
    if (tag === 'TEXTAREA' || tag === 'SELECT') return true;
    if (tag === 'INPUT') {
      const t = (el.type || 'text').toLowerCase();
      return !['button', 'submit', 'reset', 'checkbox', 'radio', 'image', 'file', 'color', 'range'].includes(t);
    }
    return Boolean(el.isContentEditable);
  }

  function elementPriority(el) {
    const tag = el.tagName;
    if (tag === 'A' || tag === 'BUTTON' || tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return 3;
    if (tag === 'VIDEO' || tag === 'SUMMARY' || tag === 'LABEL') return 2;
    const role = el.getAttribute && el.getAttribute('role');
    if (role) return 2;
    return 1;
  }

  function collectCandidates(root, out, seen) {
    if (!root || !root.querySelectorAll) return;
    let found;
    try {
      found = root.querySelectorAll(INTERACTIVE_SELECTOR);
    } catch (_) {
      return;
    }
    for (let i = 0; i < found.length; i++) {
      const el = found[i];
      if (!el || el.id === HOST_ID || seen.has(el)) continue;
      seen.add(el);
      out.push(el);
    }
    // Traverse open Shadow DOM roots (Web Components / YouTube custom elements)
    let all;
    try {
      all = root.querySelectorAll('*');
    } catch (_) {
      return;
    }
    for (let i = 0; i < all.length; i++) {
      const node = all[i];
      if (node.id === HOST_ID) continue;
      if (node.shadowRoot) {
        collectCandidates(node.shadowRoot, out, seen);
      }
    }
  }

  function containsAcrossShadow(ancestor, descendant) {
    let cur = descendant;
    while (cur) {
      if (cur === ancestor) return true;
      if (cur.parentNode) {
        cur = cur.parentNode;
      } else if (cur.host) {
        cur = cur.host;
      } else {
        break;
      }
    }
    return false;
  }

  function getRootNodeHost(node) {
    try {
      const rn = node && node.getRootNode ? node.getRootNode() : null;
      return rn && rn.host ? rn.host : null;
    } catch (_) {
      return null;
    }
  }

  function closestInteractiveAncestor(el) {
    let cur = el;
    let steps = 0;
    while (cur && steps < 6) {
      if (cur.nodeType === 1) {
        const tag = cur.tagName;
        if (tag === 'A' && cur.hasAttribute('href')) return cur;
        if (tag === 'BUTTON') return cur;
      }
      cur = cur.parentElement || getRootNodeHost(cur);
      steps++;
    }
    return null;
  }

  function getTargetRect(el, vw, vh) {
    let rect = el.getBoundingClientRect();
    if (el.tagName === 'A' && (rect.width < 4 || rect.height < 4)) {
      const media = el.querySelector('img, svg, canvas, video');
      if (media) {
        const mRect = media.getBoundingClientRect();
        if (mRect.width >= 4 && mRect.height >= 4) {
          rect = mRect;
        }
      }
    }
    if (rect.width < 4 || rect.height < 4) return null;
    const left = Math.max(0, rect.left);
    const top = Math.max(0, rect.top);
    const right = Math.min(vw, rect.right);
    const bottom = Math.min(vh, rect.bottom);
    const width = right - left;
    const height = bottom - top;
    if (width < 4 || height < 4) return null;
    if (el.tagName !== 'VIDEO' && width * height > vw * vh * 0.55) return null;
    return {
      left,
      top,
      right,
      bottom,
      width,
      height,
      cx: left + width / 2,
      cy: top + height / 2,
      area: width * height,
      rawLeft: rect.left,
      rawTop: rect.top,
    };
  }

  function isVisibleAndInteractive(el, rect) {
    if (el.disabled || (el.getAttribute && el.getAttribute('aria-disabled') === 'true')) {
      return false;
    }
    let style;
    try {
      style = window.getComputedStyle(el);
    } catch (_) {
      return false;
    }
    if (
      style.display === 'none' ||
      style.visibility === 'hidden' ||
      style.visibility === 'collapse' ||
      parseFloat(style.opacity || '1') < 0.05
    ) {
      return false;
    }
    // Check occlusion via elementFromPoint at the visible center
    let hit = null;
    try {
      hit = document.elementFromPoint(rect.cx, rect.cy);
    } catch (_) {
      return true;
    }
    if (!hit) return true;
    if (hit === el) return true;
    if (containsAcrossShadow(el, hit) || containsAcrossShadow(hit, el)) return true;

    const ancA = closestInteractiveAncestor(el);
    const ancB = closestInteractiveAncestor(hit);
    if (ancA && ancB && ancA === ancB) return true;

    // YouTube <video> is covered by .html5-video-container / player chrome overlays
    if (el.tagName === 'VIDEO') {
      const player = el.closest && el.closest('.html5-video-player');
      if (player && containsAcrossShadow(player, hit)) return true;
      let cur = hit;
      for (let i = 0; i < 4 && cur; i++) {
        if (containsAcrossShadow(cur, el)) return true;
        cur = cur.parentElement || getRootNodeHost(cur);
      }
    }

    return false;
  }

  function findInteractiveElements() {
    const vw = window.innerWidth || document.documentElement.clientWidth || 0;
    const vh = window.innerHeight || document.documentElement.clientHeight || 0;
    if (vw <= 0 || vh <= 0) return [];

    const candidates = [];
    collectCandidates(document, candidates, new Set());

    const raw = [];
    for (let i = 0; i < candidates.length; i++) {
      const el = candidates[i];
      const rect = getTargetRect(el, vw, vh);
      if (!rect) continue;
      if (!isVisibleAndInteractive(el, rect)) continue;
      const href = el.tagName === 'A' ? (el.href || '') : '';
      raw.push({
        el,
        rect,
        href,
        prio: elementPriority(el),
      });
    }

    // 1. Deduplicate nested/overlapping interactive elements (centers within 10px)
    const centerDedup = [];
    for (let i = 0; i < raw.length; i++) {
      const item = raw[i];
      let replaced = false;
      for (let j = 0; j < centerDedup.length; j++) {
        const existing = centerDedup[j];
        if (
          Math.abs(item.rect.cx - existing.rect.cx) < 10 &&
          Math.abs(item.rect.cy - existing.rect.cy) < 10
        ) {
          if (item.prio > existing.prio || (item.prio === existing.prio && containsAcrossShadow(existing.el, item.el))) {
            centerDedup[j] = item;
          }
          replaced = true;
          break;
        }
      }
      if (!replaced) centerDedup.push(item);
    }

    // 2. Deduplicate same-href <a> links within card proximity (e.g. YouTube thumbnail + title)
    const dedup = [];
    for (let i = 0; i < centerDedup.length; i++) {
      const item = centerDedup[i];
      if (!item.href) {
        dedup.push(item);
        continue;
      }
      let merged = false;
      for (let j = 0; j < dedup.length; j++) {
        const existing = dedup[j];
        if (
          existing.href === item.href &&
          Math.abs(item.rect.cy - existing.rect.cy) <= 180 &&
          Math.abs(item.rect.cx - existing.rect.cx) <= 360
        ) {
          if (item.rect.area > existing.rect.area) {
            dedup[j] = item;
          }
          merged = true;
          break;
        }
      }
      if (!merged) dedup.push(item);
    }

    // Sort in natural reading order (24px row bands top-to-bottom, then left-to-right)
    dedup.sort((a, b) => {
      const rowA = Math.floor(a.rect.top / 24);
      const rowB = Math.floor(b.rect.top / 24);
      if (rowA !== rowB) return rowA - rowB;
      return a.rect.left - b.rect.left;
    });

    return dedup.slice(0, MAX_HINTS);
  }

  function ensureOverlay() {
    if (hostEl && document.documentElement.contains(hostEl)) {
      shadowRoot.innerHTML = '';
    } else {
      hostEl = document.createElement('div');
      hostEl.id = HOST_ID;
      hostEl.style.cssText = [
        'position:fixed',
        'inset:0',
        'width:100vw',
        'height:100vh',
        'z-index:2147483647',
        'pointer-events:none',
        'margin:0',
        'padding:0',
        'border:0',
        'background:transparent',
      ].join('!important;') + '!important;';
      shadowRoot = hostEl.attachShadow({ mode: 'open' });
      (document.documentElement || document.body).appendChild(hostEl);
    }

    const style = document.createElement('style');
    style.textContent = `
      .wb-hint-badge {
        position: fixed;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        padding: 1px 4px;
        min-width: 14px;
        height: 16px;
        box-sizing: border-box;
        font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
        font-size: 11px;
        font-weight: 700;
        line-height: 1;
        letter-spacing: 0.03em;
        text-transform: uppercase;
        color: #0f172a;
        background: linear-gradient(180deg, #fde047 0%, #facc15 100%);
        border: 1px solid #a16207;
        border-radius: 3px;
        box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
        pointer-events: none;
        user-select: none;
        white-space: nowrap;
      }
      .wb-hint-badge.hidden {
        display: none;
      }
      .wb-hint-matched {
        color: #92400e;
        opacity: 0.55;
      }
      .wb-hint-hud {
        position: fixed;
        right: 14px;
        bottom: 14px;
        display: inline-flex;
        align-items: center;
        gap: 8px;
        padding: 6px 11px;
        background: rgba(15, 23, 42, 0.92);
        color: #f8fafc;
        border: 1px solid rgba(250, 204, 21, 0.55);
        border-radius: 8px;
        box-shadow: 0 6px 20px rgba(0, 0, 0, 0.45);
        font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif;
        font-size: 11px;
        line-height: 1.2;
        pointer-events: none;
        user-select: none;
      }
      .wb-hud-label {
        font-weight: 700;
        letter-spacing: 0.08em;
        color: #facc15;
      }
      .wb-hud-typed {
        font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, monospace;
        font-weight: 700;
        text-transform: uppercase;
        color: #fde047;
        padding: 1px 5px;
        border-radius: 4px;
        background: rgba(250, 204, 21, 0.16);
      }
      .wb-hud-typed:empty {
        display: none;
      }
      .wb-hud-count {
        color: #cbd5e1;
        font-variant-numeric: tabular-nums;
      }
      .wb-hud-help {
        color: #94a3b8;
        font-size: 10.5px;
      }
    `;
    shadowRoot.appendChild(style);
  }

  function showActivationRing(rect) {
    try {
      const ring = document.createElement('div');
      ring.style.cssText = [
        'position:fixed',
        `left:${Math.max(0, rect.left - 2)}px`,
        `top:${Math.max(0, rect.top - 2)}px`,
        `width:${Math.max(8, rect.width + 4)}px`,
        `height:${Math.max(8, rect.height + 4)}px`,
        'border:2px solid #facc15',
        'border-radius:4px',
        'background:rgba(250,204,21,0.16)',
        'box-shadow:0 0 0 2px rgba(15,23,42,0.45)',
        'z-index:2147483647',
        'pointer-events:none',
        'transition:opacity 180ms ease-out',
      ].join(';');
      (document.documentElement || document.body).appendChild(ring);
      setTimeout(() => {
        ring.style.opacity = '0';
        setTimeout(() => ring.remove(), 190);
      }, 60);
    } catch (_) {}
  }

  function dismissHints() {
    if (!active && !hostEl) return;
    active = false;
    typed = '';
    entries = [];
    hudEl = null;
    hudTypedEl = null;
    hudCountEl = null;
    if (hostEl) {
      hostEl.remove();
      hostEl = null;
      shadowRoot = null;
    }
  }

  function updateBadges() {
    let matches = 0;
    for (let i = 0; i < entries.length; i++) {
      const entry = entries[i];
      if (entry.code.startsWith(typed)) {
        matches++;
        entry.badge.classList.remove('hidden');
        if (typed.length > 0) {
          entry.matchedSpan.textContent = entry.code.slice(0, typed.length);
          entry.restSpan.textContent = entry.code.slice(typed.length);
        } else {
          entry.matchedSpan.textContent = '';
          entry.restSpan.textContent = entry.code;
        }
      } else {
        entry.badge.classList.add('hidden');
      }
    }
    if (hudTypedEl) hudTypedEl.textContent = typed;
    if (hudCountEl) hudCountEl.textContent = `${matches} match${matches === 1 ? '' : 'es'}`;
  }

  function showHints() {
    if (window.__wbLinkHintsEnabled === false) return;
    const found = findInteractiveElements();
    if (found.length === 0) {
      dismissHints();
      return;
    }

    ensureOverlay();
    const vw = window.innerWidth || document.documentElement.clientWidth || 1280;
    const vh = window.innerHeight || document.documentElement.clientHeight || 800;
    const codes = generateHints(found.length);
    const placed = [];

    entries = [];
    const frag = document.createDocumentFragment();
    for (let i = 0; i < found.length; i++) {
      const item = found[i];
      const code = codes[i];
      const badge = document.createElement('div');
      badge.className = 'wb-hint-badge';
      const matchedSpan = document.createElement('span');
      matchedSpan.className = 'wb-hint-matched';
      const restSpan = document.createElement('span');
      restSpan.textContent = code;
      badge.appendChild(matchedSpan);
      badge.appendChild(restSpan);

      const estW = Math.max(16, code.length * 7.5 + 10);
      const estH = 16;
      let left = Math.round(Math.min(Math.max(2, item.rect.left), vw - estW - 2));
      let top = Math.round(Math.min(Math.max(2, item.rect.top), vh - estH - 2));

      // Simple collision nudging so adjacent badges remain readable
      for (let p = 0; p < placed.length; p++) {
        const prev = placed[p];
        if (Math.abs(left - prev.left) < estW && Math.abs(top - prev.top) < estH) {
          if (top + estH + 2 <= vh - estH - 2) {
            top += estH + 1;
          } else if (left + estW + 2 <= vw - estW - 2) {
            left += estW + 2;
          }
        }
      }
      placed.push({ left, top });

      badge.style.left = left + 'px';
      badge.style.top = top + 'px';
      frag.appendChild(badge);
      entries.push({
        el: item.el,
        rect: item.rect,
        code,
        badge,
        matchedSpan,
        restSpan,
      });
    }

    hudEl = document.createElement('div');
    hudEl.className = 'wb-hint-hud';
    const hudLabel = document.createElement('span');
    hudLabel.className = 'wb-hud-label';
    hudLabel.textContent = 'HINTS';
    hudTypedEl = document.createElement('span');
    hudTypedEl.className = 'wb-hud-typed';
    hudCountEl = document.createElement('span');
    hudCountEl.className = 'wb-hud-count';
    hudCountEl.textContent = `${entries.length} match${entries.length === 1 ? '' : 'es'}`;
    const hudHelp = document.createElement('span');
    hudHelp.className = 'wb-hud-help';
    hudHelp.textContent = 'Shift+key = new tab · Esc / Ctrl = exit';

    hudEl.appendChild(hudLabel);
    hudEl.appendChild(hudTypedEl);
    hudEl.appendChild(hudCountEl);
    hudEl.appendChild(hudHelp);
    frag.appendChild(hudEl);
    shadowRoot.appendChild(frag);

    active = true;
    typed = '';
    openScrollX = window.scrollX || 0;
    openScrollY = window.scrollY || 0;
    updateBadges();
  }

  function toggleHints() {
    if (window.__wbLinkHintsEnabled === false) {
      dismissHints();
      return;
    }
    if (active) {
      dismissHints();
    } else {
      showHints();
    }
  }

  function activateEntry(entry, openInBg) {
    const el = entry.el;
    const rect = entry.rect;
    dismissHints();
    showActivationRing(rect);

    if (openInBg) {
      const link = el.tagName === 'A' && el.href ? el : (el.closest ? el.closest('a[href]') : null);
      const href = link && link.href ? link.href : '';
      if (href.startsWith('http://') || href.startsWith('https://')) {
        window.location.href = 'wb-bg-tab://open?url=' + encodeURIComponent(href);
        return;
      }
    }

    if (isTextEditable(el)) {
      try {
        el.focus();
        if (typeof el.setSelectionRange === 'function' && typeof el.value === 'string') {
          const len = el.value.length;
          el.setSelectionRange(len, len);
        }
      } catch (_) {}
      return;
    }

    try {
      if (typeof el.focus === 'function') {
        el.focus({ preventScroll: true });
      }
    } catch (_) {}

    const evtInit = {
      bubbles: true,
      cancelable: true,
      view: window,
      clientX: rect.cx,
      clientY: rect.cy,
    };
    try {
      el.dispatchEvent(new PointerEvent('pointerdown', evtInit));
    } catch (_) {}
    try {
      el.dispatchEvent(new MouseEvent('mousedown', evtInit));
    } catch (_) {}
    try {
      el.dispatchEvent(new PointerEvent('pointerup', evtInit));
    } catch (_) {}
    try {
      el.dispatchEvent(new MouseEvent('mouseup', evtInit));
    } catch (_) {}
    try {
      if (typeof el.click === 'function') {
        el.click();
      } else {
        el.dispatchEvent(new MouseEvent('click', evtInit));
      }
    } catch (_) {}
  }

  window.__wbSetLinkHintsEnabled = (enabled) => {
    window.__wbLinkHintsEnabled = Boolean(enabled);
    if (!window.__wbLinkHintsEnabled) {
      ctrlTapArmed = false;
      dismissHints();
    }
  };
  window.__wbToggleLinkHints = toggleHints;

  function swallow(e) {
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
  }

  // Capture-phase keyboard listeners (intercept YouTube shortcuts & focused inputs when active)
  window.addEventListener('keydown', (e) => {
    // Track standalone Control tap
    if (e.key === 'Control') {
      if (!e.metaKey && !e.altKey && !e.shiftKey && !e.repeat) {
        ctrlTapArmed = true;
        ctrlDownAt = Date.now();
      }
      if (active) swallow(e);
      return;
    }

    // Any other key pressed while Control is held cancels the standalone tap
    if (ctrlTapArmed) {
      ctrlTapArmed = false;
    }

    if (!active) return;

    // Allow browser/system shortcuts using Cmd, Ctrl, or Alt to pass through
    if (e.metaKey || e.ctrlKey || e.altKey) {
      dismissHints();
      return;
    }

    swallow(e);

    if (e.key === 'Escape') {
      dismissHints();
      return;
    }

    if (e.key === 'Backspace') {
      if (typed.length === 0) {
        dismissHints();
      } else {
        typed = typed.slice(0, -1);
        updateBadges();
      }
      return;
    }

    if (e.key === 'Shift') {
      return;
    }

    if (e.key.length === 1) {
      const ch = e.key.toLowerCase();
      if (!HINT_CHARS.includes(ch)) {
        dismissHints();
        return;
      }
      const nextTyped = typed + ch;
      const matches = entries.filter((entry) => entry.code.startsWith(nextTyped));
      if (matches.length === 0) {
        dismissHints();
        return;
      }
      const exact = matches.find((entry) => entry.code === nextTyped);
      if (exact) {
        activateEntry(exact, e.shiftKey);
        return;
      }
      typed = nextTyped;
      updateBadges();
    }
  }, true);

  window.addEventListener('keypress', (e) => {
    if (!active) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    swallow(e);
  }, true);

  window.addEventListener('keyup', (e) => {
    if (e.key === 'Control') {
      if (ctrlTapArmed) {
        const elapsed = Date.now() - ctrlDownAt;
        ctrlTapArmed = false;
        if (elapsed < TAP_MAX_MS && window.__wbLinkHintsEnabled !== false) {
          swallow(e);
          toggleHints();
          return;
        }
      }
      if (active) swallow(e);
      return;
    }

    if (!active) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    swallow(e);
  }, true);

  // Cancel armed Ctrl tap or dismiss active hints on pointer/scroll/focus changes
  window.addEventListener('mousedown', () => {
    ctrlTapArmed = false;
    if (active) dismissHints();
  }, true);

  window.addEventListener('wheel', () => {
    ctrlTapArmed = false;
    if (active) dismissHints();
  }, { capture: true, passive: true });

  window.addEventListener('scroll', () => {
    if (!active) return;
    const dx = Math.abs((window.scrollX || 0) - openScrollX);
    const dy = Math.abs((window.scrollY || 0) - openScrollY);
    if (dx > 12 || dy > 12) {
      dismissHints();
    }
  }, { capture: true, passive: true });

  window.addEventListener('resize', () => {
    if (active) dismissHints();
  }, true);

  window.addEventListener('blur', () => {
    ctrlTapArmed = false;
  });

  document.addEventListener('visibilitychange', () => {
    ctrlTapArmed = false;
    if (document.hidden && active) dismissHints();
  });
})();
"#;

/// Updates the enabled flag for keyboard link hints in a webview (and dismisses if disabled).
pub fn link_hints_config_js(enabled: bool) -> String {
    let flag = if enabled { "true" } else { "false" };
    format!(
        "(() => {{\n\
           window.__wbLinkHintsEnabled = {flag};\n\
           if (typeof window.__wbSetLinkHintsEnabled === 'function') {{\n\
             window.__wbSetLinkHintsEnabled({flag});\n\
           }}\n\
         }})();"
    )
}

/// Toggles keyboard link hints on the target webview if installed.
pub const TOGGLE_LINK_HINTS_JS: &str =
    "(() => { if (typeof window.__wbToggleLinkHints === 'function') window.__wbToggleLinkHints(); })();";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_hints_js_contains_core_mechanics() {
        assert!(LINK_HINTS_JS.contains("window.__wbLinkHintsInstalled"));
        assert!(LINK_HINTS_JS.contains("window.__wbToggleLinkHints"));
        assert!(LINK_HINTS_JS.contains("window.__wbSetLinkHintsEnabled"));
        assert!(LINK_HINTS_JS.contains("wb-link-hints-host"));
        assert!(LINK_HINTS_JS.contains("html5-video-player"));
        assert!(LINK_HINTS_JS.contains("wb-bg-tab://open?url="));
    }

    #[test]
    fn link_hints_config_js_toggles_flag() {
        let on = link_hints_config_js(true);
        let off = link_hints_config_js(false);
        assert!(on.contains("window.__wbLinkHintsEnabled = true;"));
        assert!(on.contains("window.__wbSetLinkHintsEnabled(true);"));
        assert!(off.contains("window.__wbLinkHintsEnabled = false;"));
        assert!(off.contains("window.__wbSetLinkHintsEnabled(false);"));
    }

    #[test]
    fn toggle_link_hints_js_calls_hook() {
        assert!(TOGGLE_LINK_HINTS_JS.contains("window.__wbToggleLinkHints"));
    }
}
