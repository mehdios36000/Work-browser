import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

interface SecondaryWindowSnapshot {
  url: string;
  title: string;
  loading: boolean;
}

const params = new URLSearchParams(window.location.search);
const winLabel = params.get("win") || "";

const btnBack = document.getElementById("sec-back") as HTMLButtonElement;
const btnForward = document.getElementById("sec-forward") as HTMLButtonElement;
const btnReload = document.getElementById("sec-reload") as HTMLButtonElement;
const omniboxForm = document.getElementById("sec-omnibox-form") as HTMLFormElement;
const omniboxInput = document.getElementById("sec-omnibox-input") as HTMLInputElement;
const btnHints = document.getElementById("sec-hints") as HTMLButtonElement;
const btnCopy = document.getElementById("sec-copy") as HTMLButtonElement;
const btnMoveMain = document.getElementById("sec-move-main") as HTMLButtonElement;
const btnNewWindow = document.getElementById("sec-new-window") as HTMLButtonElement;
const loadingBar = document.getElementById("sec-loading-bar") as HTMLDivElement;

let currentUrl = "";
let copyTimer: number | null = null;

function applyState(snap: SecondaryWindowSnapshot): void {
  currentUrl = snap.url || "";
  if (document.activeElement !== omniboxInput) {
    omniboxInput.value = currentUrl;
  }
  loadingBar.classList.toggle("active", Boolean(snap.loading));
}

if (winLabel) {
  void invoke<SecondaryWindowSnapshot>("sec_get_state", { winLabel })
    .then(applyState)
    .catch(() => {});
}

void listen<SecondaryWindowSnapshot>("sec-nav-update", (event) => {
  applyState(event.payload);
});

void listen("sec-focus-omnibox", () => {
  omniboxInput.focus();
  omniboxInput.select();
});

btnBack.addEventListener("click", () => {
  if (!winLabel) return;
  void invoke("sec_nav_action", { winLabel, action: "back" });
});

btnForward.addEventListener("click", () => {
  if (!winLabel) return;
  void invoke("sec_nav_action", { winLabel, action: "forward" });
});

btnReload.addEventListener("click", () => {
  if (!winLabel) return;
  void invoke("sec_nav_action", { winLabel, action: "reload" });
});

omniboxForm.addEventListener("submit", (e) => {
  e.preventDefault();
  if (!winLabel) return;
  const input = omniboxInput.value.trim();
  if (!input) return;
  omniboxInput.blur();
  void invoke("sec_navigate", { winLabel, input });
});

omniboxInput.addEventListener("focus", () => {
  omniboxInput.select();
});

omniboxInput.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    omniboxInput.value = currentUrl;
    omniboxInput.blur();
  }
});

btnHints.addEventListener("click", () => {
  if (!winLabel) return;
  void invoke("sec_toggle_hints", { winLabel });
});

btnCopy.addEventListener("click", () => {
  if (!currentUrl) return;
  void navigator.clipboard?.writeText(currentUrl);
  btnCopy.classList.add("copied");
  if (copyTimer !== null) {
    window.clearTimeout(copyTimer);
  }
  copyTimer = window.setTimeout(() => {
    btnCopy.classList.remove("copied");
    copyTimer = null;
  }, 1200);
});

btnMoveMain.addEventListener("click", () => {
  if (!winLabel) return;
  void invoke("sec_move_to_main", { winLabel });
});

btnNewWindow.addEventListener("click", () => {
  void invoke("open_new_window", { url: null });
});

// Standalone Control tap forwarding when focus is in the secondary chrome bar
let ctrlTapArmed = false;
let ctrlDownAt = 0;

window.addEventListener("keydown", (e) => {
  if (e.key === "Control") {
    if (!e.metaKey && !e.altKey && !e.shiftKey && !e.repeat) {
      ctrlTapArmed = true;
      ctrlDownAt = Date.now();
    }
    return;
  }
  ctrlTapArmed = false;
});

window.addEventListener("keyup", (e) => {
  if (e.key !== "Control" || !ctrlTapArmed) return;
  const elapsed = Date.now() - ctrlDownAt;
  ctrlTapArmed = false;
  if (elapsed >= 800 || !winLabel) return;
  e.preventDefault();
  void invoke("sec_toggle_hints", { winLabel });
});

window.addEventListener("mousedown", () => {
  ctrlTapArmed = false;
}, true);

window.addEventListener("blur", () => {
  ctrlTapArmed = false;
});
